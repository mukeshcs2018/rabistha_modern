use std::time::Duration;

use apalis::prelude::*;
use apalis_postgres::{Config as PgQueueConfig, PostgresStorage};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::oneshot;
use tower::retry::backoff::{ExponentialBackoffMaker, MakeBackoff};
use uuid::Uuid;

use crate::{error::AppError, modules::media::service::process_media_job, state::AppState};

pub const PRODUCT_MEDIA_QUEUE: &str = "product_media_process";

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

pub async fn run_background_workers(state: AppState, mut shutdown_rx: oneshot::Receiver<()>) {
    let storage = build_media_storage(&state.db).with_pubsub();
    let backoff = ExponentialBackoffMaker::default().make_backoff();
    let retry_policy = RetryPolicy::retries(2).with_backoff(backoff);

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
        let _ = (&mut shutdown_rx).await;
        Ok(())
    };

    if let Err(err) = monitor.run_with_signal(signal).await {
        tracing::error!(error = %err, "background worker monitor exited with error");
    }
}
