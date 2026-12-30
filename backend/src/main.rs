#![forbid(unsafe_code)]

use std::net::SocketAddr;

use tokio::net::TcpListener;
use tracing_subscriber::{EnvFilter, fmt};

use rabistha_backend::{
    app::build_app,
    config::{Config, LogFormat},
    state::{AppState, create_lazy_pool},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Load repository-root .env if present (shell environment variables still take precedence).
    dotenvy::dotenv().ok();

    let config = Config::from_env().map_err(|err| {
        eprintln!("Configuration error: {err}");
        err
    })?;

    init_tracing(&config)?;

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

fn init_tracing(config: &Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let env_filter = EnvFilter::try_new(&config.rust_log)?;

    match config.log_format {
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
