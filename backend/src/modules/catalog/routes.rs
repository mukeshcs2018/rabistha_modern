use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::catalog::handlers, state::AppState};

pub fn catalog_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list_public_categories))
        .routes(routes!(handlers::list_public_products))
        .routes(routes!(handlers::get_public_product))
        .routes(routes!(
            handlers::list_admin_categories,
            handlers::create_category
        ))
        .routes(routes!(handlers::update_category))
        .routes(routes!(
            handlers::list_admin_products,
            handlers::create_product
        ))
        .routes(routes!(
            handlers::get_admin_product,
            handlers::update_product
        ))
        .routes(routes!(handlers::create_variant))
        .routes(routes!(handlers::update_variant))
}
