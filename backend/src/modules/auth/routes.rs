use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::auth::handlers, state::AppState};

pub fn auth_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::otp_request))
        .routes(routes!(handlers::signup))
        .routes(routes!(handlers::login))
        .routes(routes!(handlers::otp_login))
        .routes(routes!(handlers::password_reset_confirm))
        .routes(routes!(handlers::logout))
        .routes(routes!(handlers::revoke_all_sessions))
}
