use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::cart::handlers, state::AppState};

pub fn cart_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::get_cart, handlers::clear_cart))
        .routes(routes!(handlers::add_cart_item))
        .routes(routes!(
            handlers::update_cart_item,
            handlers::delete_cart_item
        ))
        .routes(routes!(
            handlers::list_measurement_profiles,
            handlers::create_measurement_profile
        ))
        .routes(routes!(handlers::delete_measurement_profile))
}
