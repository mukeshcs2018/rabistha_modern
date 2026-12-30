use axum::{
    Json,
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    response::{IntoResponse, Response},
};

use crate::{
    error::{AppError, ErrorEnvelope},
    modules::auth::{dto::MeResponse, extractors::AuthenticatedUser},
};

#[utoipa::path(
    get,
    path = "/me",
    tag = "users",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Current authenticated user", body = MeResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Account disabled or missing permission", body = ErrorEnvelope)
    )
)]
pub async fn me(auth: AuthenticatedUser) -> Result<Response, AppError> {
    auth.require_permission("profile:read")?;

    let mut response = (StatusCode::OK, Json(MeResponse { user: auth.user })).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store, private"));
    Ok(response)
}
