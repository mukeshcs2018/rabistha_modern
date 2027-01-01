use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::shipping::handlers, state::AppState};

pub fn shipping_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::quote_shipping))
        .routes(routes!(handlers::get_admin_shipping))
        .routes(routes!(handlers::update_shipping_settings))
        .routes(routes!(handlers::create_shipping_zone))
        .routes(routes!(handlers::update_shipping_zone))
        .routes(routes!(handlers::upsert_pincode))
        .routes(routes!(handlers::bulk_upsert_pincodes))
}
