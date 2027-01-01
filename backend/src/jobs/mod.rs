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
    modules::{
        cart::service::prune_expired_carts,
        media::service::process_media_job,
        payments::service::{process_webhook_event, reconcile_expired_pending_orders},
    },
    state::AppState,
};

pub const PRODUCT_MEDIA_QUEUE: &str = "product_media_process";
pub const RAZORPAY_WEBHOOK_QUEUE: &str = "razorpay_webhook_process";
const CART_PRUNE_INTERVAL: Duration = Duration::from_secs(3600);
const PAYMENT_RECONCILE_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessProductMediaJob {
    pub media_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessRazorpayWebhookJob {
    pub webhook_event_id: Uuid,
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

#[must_use]
pub fn build_webhook_storage(pool: &PgPool) -> PostgresStorage<ProcessRazorpayWebhookJob> {
    let config = PgQueueConfig::default()
        .queue(RAZORPAY_WEBHOOK_QUEUE)
        .batch_size(4)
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

async fn handle_razorpay_webhook_job(
    job: ProcessRazorpayWebhookJob,
    state: Data<AppState>,
) -> Result<(), AppError> {
    process_webhook_event(&state, job.webhook_event_id).await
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

async fn run_payment_reconciliation_loop(
    state: AppState,
    mut stop_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(PAYMENT_RECONCILE_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                match reconcile_expired_pending_orders(&state).await {
                    Ok(count) if count > 0 => {
                        tracing::info!(reconciled = count, "reconciled expired pending orders");
                    }
                    Ok(_) => {}
                    Err(err) => {
                        tracing::warn!(error = ?err, "payment reconciliation tick failed");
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
    let media_storage = build_media_storage(&state.db).with_pubsub();
    let webhook_storage = build_webhook_storage(&state.db).with_pubsub();
    let backoff = ExponentialBackoffMaker::default().make_backoff();
    let media_retry = RetryPolicy::retries(2).with_backoff(backoff.clone());
    let webhook_retry = RetryPolicy::retries(3).with_backoff(backoff);

    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let cleanup_handle = tokio::spawn(run_cart_cleanup_loop(state.db.clone(), stop_rx.clone()));
    let reconcile_handle = tokio::spawn(run_payment_reconciliation_loop(state.clone(), stop_rx));

    let media_state = state.clone();
    let webhook_state = state;
    let monitor = Monitor::new()
        .shutdown_timeout(Duration::from_secs(10))
        .on_event(|worker, event| {
            tracing::debug!(worker = %worker.name(), ?event, "apalis worker event");
        })
        .register(move |restart_idx| {
            WorkerBuilder::new(format!("product-media-worker-{restart_idx}"))
                .backend(media_storage.clone())
                .data(media_state.clone())
                .retry(media_retry.clone())
                .build(handle_product_media_job)
        })
        .register(move |restart_idx| {
            WorkerBuilder::new(format!("razorpay-webhook-worker-{restart_idx}"))
                .backend(webhook_storage.clone())
                .data(webhook_state.clone())
                .retry(webhook_retry.clone())
                .build(handle_razorpay_webhook_job)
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
    let _ = reconcile_handle.await;
}
