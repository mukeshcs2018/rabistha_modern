pub mod health;

use axum::{Router, routing::get};

use crate::state::AppState;

pub fn health_router() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(health::live))
        .route("/health/ready", get(health::ready))
}
