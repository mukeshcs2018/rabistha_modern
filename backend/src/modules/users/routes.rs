use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::users::handlers, state::AppState};

pub fn users_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::me, handlers::update_me))
        .routes(routes!(handlers::list_addresses, handlers::create_address))
        .routes(routes!(handlers::update_address, handlers::delete_address))
}
