use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::media::handlers, state::AppState};

pub fn media_upload_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(handlers::upload_product_media))
}

pub fn media_json_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::reorder_product_media))
        .routes(routes!(
            handlers::update_product_media,
            handlers::delete_product_media
        ))
}
