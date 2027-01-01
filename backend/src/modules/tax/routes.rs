use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::tax::handlers, state::AppState};

pub fn tax_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::preview_tax))
        .routes(routes!(handlers::get_admin_tax))
        .routes(routes!(handlers::update_tax_settings))
        .routes(routes!(handlers::create_tax_rule))
        .routes(routes!(handlers::update_tax_rule))
}
