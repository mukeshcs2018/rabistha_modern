use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use serde::Serialize;

use crate::{error::AppError, state::AppState};

#[derive(Serialize)]
struct LiveResponse {
    status: &'static str,
}

#[derive(Serialize)]
struct ReadyResponse {
    status: &'static str,
    checks: ReadyChecks,
}

#[derive(Serialize)]
struct ReadyChecks {
    database: &'static str,
}

pub async fn live() -> impl IntoResponse {
    (StatusCode::OK, Json(LiveResponse { status: "ok" }))
}

pub async fn ready(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let check = tokio::time::timeout(
        state.config.db_acquire_timeout,
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&state.db),
    )
    .await;

    match check {
        Ok(Ok(1)) => Ok((
            StatusCode::OK,
            Json(ReadyResponse {
                status: "ready",
                checks: ReadyChecks { database: "ok" },
            }),
        )),
        Ok(Ok(_)) => {
            tracing::error!("database readiness query returned unexpected value");
            Err(AppError::service_unavailable("Database is not ready."))
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "database readiness check failed");
            Err(AppError::service_unavailable("Database is not ready."))
        }
        Err(_) => {
            tracing::warn!("database readiness check timed out");
            Err(AppError::service_unavailable("Database is not ready."))
        }
    }
}
