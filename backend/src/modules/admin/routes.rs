use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::admin::handlers, state::AppState};

pub fn admin_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list_users))
        .routes(routes!(handlers::get_user))
        .routes(routes!(handlers::block_user))
        .routes(routes!(handlers::unblock_user))
        .routes(routes!(handlers::set_user_roles))
        .routes(routes!(handlers::list_audit_logs))
}
