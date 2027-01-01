use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath},
    middleware::attach_no_store,
    modules::{
        auth::extractors::AuthenticatedUser,
        wishlist::{
            dto::{PutWishlistPayload, WishlistListResponse, WishlistMutationResponse},
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/wishlist",
    tag = "wishlist",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Customer saved wishlist items", body = WishlistListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope)
    )
)]
pub async fn list_wishlist(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("profile:read")?;
    let body = service::list_wishlist(&state, auth.user.id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    put,
    path = "/wishlist/{product_id}",
    tag = "wishlist",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("product_id" = Uuid, Path, description = "Product ID")),
    request_body = PutWishlistPayload,
    responses(
        (status = 200, description = "Product saved to wishlist", body = WishlistMutationResponse),
        (status = 400, description = "Invalid colourway variant", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Product not found", body = ErrorEnvelope)
    )
)]
pub async fn put_wishlist_item(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
    AppJson(payload): AppJson<PutWishlistPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let body = service::save_wishlist_item(
        &state,
        auth.user.id,
        product_id,
        payload.preferred_variant_id,
    )
    .await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/wishlist/{product_id}",
    tag = "wishlist",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("product_id" = Uuid, Path, description = "Product ID")),
    responses(
        (status = 200, description = "Product removed from wishlist", body = WishlistMutationResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope)
    )
)]
pub async fn delete_wishlist_item(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let body = service::remove_wishlist_item(&state, auth.user.id, product_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
