use std::time::Duration;

use apalis::prelude::*;
use apalis_postgres::{Config as PgQueueConfig, PostgresStorage};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::oneshot;
use tower::retry::backoff::{ExponentialBackoffMaker, MakeBackoff};
use uuid::Uuid;

use crate::{
    error::AppError,
    modules::{cart::service::prune_expired_carts, media::service::process_media_job},
    state::AppState,
};

pub const PRODUCT_MEDIA_QUEUE: &str = "product_media_process";
const CART_PRUNE_INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessProductMediaJob {
    pub media_id: Uuid,
}

#[must_use]
pub fn build_media_storage(pool: &PgPool) -> PostgresStorage<ProcessProductMediaJob> {
    let config = PgQueueConfig::default()
        .queue(PRODUCT_MEDIA_QUEUE)
        .batch_size(1)
        .heartbeat_interval(Duration::from_secs(5))
        .lock_tasks(false);
    PostgresStorage::new(pool).with_config(config)
}

async fn handle_product_media_job(
    job: ProcessProductMediaJob,
    state: Data<AppState>,
) -> Result<(), AppError> {
    process_media_job(&state, job.media_id).await
}

async fn run_cart_cleanup_loop(pool: PgPool, mut stop_rx: tokio::sync::watch::Receiver<bool>) {
    let mut ticker = tokio::time::interval(CART_PRUNE_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Delay the first sweep by one full tick to keep cold startup DB-lazy when offline.
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                match prune_expired_carts(&pool).await {
                    Ok(deleted) if deleted > 0 => {
                        tracing::info!(deleted, "pruned expired carts");
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::warn!(error = %err, "expired cart cleanup tick failed");
                    }
                }
            }
            changed = stop_rx.changed() => {
                if changed.is_err() || *stop_rx.borrow() {
                    break;
                }
            }
        }
    }
}

pub async fn run_background_workers(state: AppState, shutdown_rx: oneshot::Receiver<()>) {
    let storage = build_media_storage(&state.db).with_pubsub();
    let backoff = ExponentialBackoffMaker::default().make_backoff();
    let retry_policy = RetryPolicy::retries(2).with_backoff(backoff);

    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let cleanup_handle = tokio::spawn(run_cart_cleanup_loop(state.db.clone(), stop_rx));

    let worker_state = state.clone();
    let monitor = Monitor::new()
        .shutdown_timeout(Duration::from_secs(10))
        .on_event(|worker, event| {
            tracing::debug!(worker = %worker.name(), ?event, "apalis worker event");
        })
        .register(move |restart_idx| {
            WorkerBuilder::new(format!("product-media-worker-{restart_idx}"))
                .backend(storage.clone())
                .data(worker_state.clone())
                .retry(retry_policy.clone())
                .build(handle_product_media_job)
        });

    let signal = async move {
        let _ = shutdown_rx.await;
        let _ = stop_tx.send(true);
        Ok(())
    };

    if let Err(err) = monitor.run_with_signal(signal).await {
        tracing::error!(error = %err, "background worker monitor exited with error");
    }

    let _ = cleanup_handle.await;
}
