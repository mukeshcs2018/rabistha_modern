use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::returns::handlers, state::AppState};

pub fn returns_json_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::get_public_return_settings))
        .routes(routes!(handlers::presign_return_photo))
        .routes(routes!(handlers::create_return_request))
        .routes(routes!(handlers::list_customer_returns))
        .routes(routes!(handlers::get_customer_return_detail))
        .routes(routes!(handlers::stream_return_photo))
        .routes(routes!(
            handlers::get_admin_return_settings,
            handlers::update_admin_return_settings
        ))
        .routes(routes!(handlers::list_admin_returns))
        .routes(routes!(handlers::get_admin_return_detail))
        .routes(routes!(handlers::approve_admin_return))
        .routes(routes!(handlers::reject_admin_return))
}

pub fn returns_upload_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(handlers::upload_return_photo))
}
