#![forbid(unsafe_code)]

use std::{net::SocketAddr, str::FromStr};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;
use tracing_subscriber::{EnvFilter, fmt};

use rabistha_backend::{
    MIGRATOR,
    app::build_app,
    config::{Config, LogFormat, MigrateConfig},
    state::{AppState, create_lazy_pool},
};

#[derive(Debug, PartialEq, Eq)]
enum CliCommand {
    Serve,
    Migrate,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Load repository-root .env if present (shell environment variables still take precedence).
    dotenvy::dotenv().ok();

    let command = parse_command(std::env::args().skip(1)).map_err(|msg| {
        eprintln!("{msg}");
        std::io::Error::new(std::io::ErrorKind::InvalidInput, msg)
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
            MIGRATOR.run(&db).await?;
            tracing::info!("database migrations complete");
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

    let db = create_lazy_pool(&config)?;
    let addr = SocketAddr::new(config.api_host, config.api_port);
    let state = AppState::new(db.clone(), config);
    let app = build_app(state);

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "rabistha backend listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("shutting down database pool");
    db.close().await;
    tracing::info!("shutdown complete");

    Ok(())
}

fn parse_command<I, S>(args: I) -> Result<CliCommand, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    match (iter.next().as_ref().map(AsRef::as_ref), iter.next()) {
        (None | Some("serve"), None) => Ok(CliCommand::Serve),
        (Some("migrate"), None) => Ok(CliCommand::Migrate),
        _ => Err("usage: rabistha-backend [serve|migrate]".to_owned()),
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
    fn parses_serve_and_migrate_commands() {
        assert_eq!(parse_command::<[&str; 0], &str>([]), Ok(CliCommand::Serve));
        assert_eq!(parse_command(["serve"]), Ok(CliCommand::Serve));
        assert_eq!(parse_command(["migrate"]), Ok(CliCommand::Migrate));
        assert!(parse_command(["unknown"]).is_err());
        assert!(parse_command(["migrate", "extra"]).is_err());
    }
}
