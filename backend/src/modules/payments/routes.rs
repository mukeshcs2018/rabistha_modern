use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::payments::handlers, state::AppState};

pub fn payments_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::verify_payment))
        .routes(routes!(handlers::razorpay_callback_redirect))
        .routes(routes!(handlers::razorpay_webhook))
        .routes(routes!(handlers::create_admin_refund))
        .routes(routes!(handlers::retry_admin_refund))
        .routes(routes!(handlers::list_admin_webhook_events))
        .routes(routes!(handlers::retry_admin_webhook_event))
}
