#![forbid(unsafe_code)]

use std::{
    io::{self, BufRead, Write},
    net::SocketAddr,
    str::FromStr,
};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;
use tracing_subscriber::{EnvFilter, fmt};
use zeroize::Zeroizing;

use rabistha_backend::{
    app::build_app,
    config::{AdminCliConfig, Config, LogFormat, MigrateConfig},
    jobs::run_background_workers,
    modules::auth::{
        password::PasswordService, service::create_or_promote_admin, totp::TotpService,
    },
    modules::media::vips_proc::ensure_vips_ready,
    run_migrations,
    state::{AppState, create_lazy_pool},
};

#[derive(Debug, PartialEq, Eq)]
enum CliCommand {
    Serve,
    Migrate,
    CreateAdmin { email: String, full_name: String },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Load repository-root .env if present (shell environment variables still take precedence).
    dotenvy::dotenv().ok();

    let command = parse_command(std::env::args().skip(1)).map_err(|msg| {
        eprintln!("{msg}");
        io::Error::new(io::ErrorKind::InvalidInput, msg)
    })?;

    match command {
        CliCommand::Migrate => {
            let migrate_cfg = MigrateConfig::from_env().map_err(|err| {
                eprintln!("Configuration error: {err}");
                err
            })?;
            init_tracing(&migrate_cfg.rust_log, migrate_cfg.log_format)?;

            let connect_options = PgConnectOptions::from_str(&migrate_cfg.database_url)?;
            let db = PgPoolOptions::new()
                .max_connections(2)
                .acquire_timeout(migrate_cfg.db_acquire_timeout)
                .connect_lazy_with(connect_options);

            tracing::info!("running database migrations");
            run_migrations(&db).await?;
            tracing::info!("database migrations complete");
            db.close().await;
            return Ok(());
        }
        CliCommand::CreateAdmin { email, full_name } => {
            let admin_cfg = AdminCliConfig::from_env().map_err(|err| {
                eprintln!("Configuration error: {err}");
                err
            })?;
            init_tracing(&admin_cfg.rust_log, admin_cfg.log_format)?;

            let password = read_admin_password()?;
            let connect_options = PgConnectOptions::from_str(&admin_cfg.database_url)?;
            let db = PgPoolOptions::new()
                .max_connections(2)
                .acquire_timeout(admin_cfg.db_acquire_timeout)
                .connect_lazy_with(connect_options);

            let passwords = PasswordService::new(admin_cfg.password_hash_concurrency);
            let totp = TotpService::new(admin_cfg.totp_encryption_key);
            let created = create_or_promote_admin(
                &db,
                &passwords,
                &totp,
                &email,
                &full_name,
                password.to_string(),
            )
            .await?;

            tracing::info!(user_id = %created.user_id, "admin account provisioned via CLI");
            println!("Admin account provisioned.");
            println!("User ID: {}", created.user_id);
            println!("Email: {}", created.email);
            println!("TOTP Base32 Secret: {}", *created.base32_secret);
            println!("TOTP Provisioning URI: {}", created.otpauth_url);
            println!(
                "Store the TOTP secret in your authenticator app now; it will not be shown again."
            );

            db.close().await;
            return Ok(());
        }
        CliCommand::Serve => {}
    }

    let config = Config::from_env().map_err(|err| {
        eprintln!("Configuration error: {err}");
        err
    })?;

    init_tracing(&config.rust_log, config.log_format)?;

    if !config.vips_block_untrusted {
        tracing::warn!(
            "VIPS_BLOCK_UNTRUSTED=1 is not set; set VIPS_BLOCK_UNTRUSTED=1 before starting"
        );
    }
    ensure_vips_ready().map_err(io::Error::other)?;

    let db = create_lazy_pool(&config)?;
    let addr = SocketAddr::new(config.api_host, config.api_port);
    let state = AppState::from_config(db.clone(), config)?;
    let app = build_app(state.clone());

    let (worker_shutdown_tx, worker_shutdown_rx) = tokio::sync::oneshot::channel();
    let worker_handle = tokio::spawn(run_background_workers(state, worker_shutdown_rx));

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "rabistha backend listening");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        let _ = worker_shutdown_tx.send(());
    })
    .await?;

    tracing::info!("waiting for background workers to drain");
    let _ = worker_handle.await;

    tracing::info!("shutting down database pool");
    db.close().await;
    tracing::info!("shutdown complete");

    Ok(())
}

fn read_admin_password() -> Result<Zeroizing<String>, io::Error> {
    if let Ok(raw) = std::env::var("ADMIN_INITIAL_PASSWORD") {
        let secret = Zeroizing::new(raw);
        if secret.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "ADMIN_INITIAL_PASSWORD must not be empty",
            ));
        }
        return Ok(secret);
    }

    eprint!("Enter admin password (min 12 chars): ");
    io::stderr().flush()?;
    let mut line = Zeroizing::new(String::new());
    io::stdin().lock().read_line(&mut line)?;
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    if line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Admin password must not be empty",
        ));
    }
    Ok(line)
}

const CLI_USAGE: &str =
    "usage: rabistha-backend [serve | migrate | create-admin --email <email> [--name <full_name>]]";

fn parse_command<I, S>(args: I) -> Result<CliCommand, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(CliCommand::Serve);
    };

    match first.as_ref() {
        "serve" => {
            if iter.next().is_some() {
                return Err(CLI_USAGE.to_owned());
            }
            Ok(CliCommand::Serve)
        }
        "migrate" => {
            if iter.next().is_some() {
                return Err(CLI_USAGE.to_owned());
            }
            Ok(CliCommand::Migrate)
        }
        "create-admin" => {
            let mut email: Option<String> = None;
            let mut full_name: Option<String> = None;

            while let Some(arg) = iter.next() {
                let s = arg.as_ref();
                if let Some(val) = s.strip_prefix("--email=") {
                    email = Some(val.to_owned());
                } else if s == "--email" {
                    let val = iter.next().ok_or_else(|| CLI_USAGE.to_owned())?;
                    email = Some(val.as_ref().to_owned());
                } else if let Some(val) = s.strip_prefix("--name=") {
                    full_name = Some(val.to_owned());
                } else if s == "--name" {
                    let val = iter.next().ok_or_else(|| CLI_USAGE.to_owned())?;
                    full_name = Some(val.as_ref().to_owned());
                } else {
                    return Err(CLI_USAGE.to_owned());
                }
            }

            let Some(email) = email.filter(|e| !e.trim().is_empty()) else {
                return Err(CLI_USAGE.to_owned());
            };
            let full_name = full_name
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "Rabistha Admin".to_owned());

            Ok(CliCommand::CreateAdmin { email, full_name })
        }
        _ => Err(CLI_USAGE.to_owned()),
    }
}

fn init_tracing(
    rust_log: &str,
    log_format: LogFormat,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let env_filter = EnvFilter::try_new(rust_log)?;

    match log_format {
        LogFormat::Json => {
            fmt()
                .with_env_filter(env_filter)
                .json()
                .with_current_span(true)
                .with_span_list(false)
                .init();
        }
        LogFormat::Pretty => {
            fmt().with_env_filter(env_filter).pretty().init();
        }
    }

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "failed to install Ctrl+C handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sigterm) => {
                sigterm.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to install SIGTERM handler");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {
            tracing::info!("received SIGINT, starting graceful shutdown");
        }
        () = terminate => {
            tracing::info!("received SIGTERM, starting graceful shutdown");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CliCommand, parse_command};

    #[test]
    fn parses_serve_migrate_and_create_admin_commands() {
        assert_eq!(parse_command::<[&str; 0], &str>([]), Ok(CliCommand::Serve));
        assert_eq!(parse_command(["serve"]), Ok(CliCommand::Serve));
        assert_eq!(parse_command(["migrate"]), Ok(CliCommand::Migrate));
        assert_eq!(
            parse_command([
                "create-admin",
                "--email",
                "admin@rabistha.in",
                "--name",
                "Founder"
            ]),
            Ok(CliCommand::CreateAdmin {
                email: "admin@rabistha.in".to_owned(),
                full_name: "Founder".to_owned(),
            })
        );
        assert_eq!(
            parse_command(["create-admin", "--email=admin@rabistha.in"]),
            Ok(CliCommand::CreateAdmin {
                email: "admin@rabistha.in".to_owned(),
                full_name: "Rabistha Admin".to_owned(),
            })
        );
        assert!(parse_command(["create-admin"]).is_err());
        assert!(parse_command(["unknown"]).is_err());
        assert!(parse_command(["migrate", "extra"]).is_err());
    }
}
