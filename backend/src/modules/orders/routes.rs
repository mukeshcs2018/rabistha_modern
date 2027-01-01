use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::orders::handlers, state::AppState};

pub fn orders_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::get_checkout_summary))
        .routes(routes!(handlers::create_checkout))
        .routes(routes!(handlers::list_orders))
        .routes(routes!(handlers::get_order_detail))
        .routes(routes!(handlers::cancel_pending_order))
}
