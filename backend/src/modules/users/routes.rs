use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::users::handlers, state::AppState};

pub fn users_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(handlers::me))
}
