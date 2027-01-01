use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header::SET_COOKIE},
    response::{IntoResponse, Response},
};
use cookie::{Cookie, SameSite, time::Duration as CookieDuration};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath},
    middleware::{attach_no_store, origin::verify_trusted_origin},
    modules::{
        auth::{
            dto::ClientTypeDto,
            extractors::{
                AuthenticatedUser, OptionalAuthenticatedUser, extract_bearer_token,
                extract_cookie_token,
            },
            service::hash_session_token,
        },
        cart::{
            dto::{
                AddCartItemPayload, CartResponse, CreateMeasurementProfilePayload,
                MeasurementProfileResponse, MeasurementProfilesListResponse, UpdateCartItemPayload,
            },
            service::{self, CartOwner, GUEST_CART_TTL_DAYS},
        },
    },
    state::AppState,
};

pub static X_CART_TOKEN: HeaderName = HeaderName::from_static("x-cart-token");

#[must_use]
pub fn extract_guest_cart_token(headers: &HeaderMap, state: &AppState) -> (Option<String>, bool) {
    let header_token = headers
        .get(&X_CART_TOKEN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cookie_token = extract_cookie_token(headers, state.config.cart_cookie_name());
    let has_cookie = cookie_token.is_some();
    (header_token.or(cookie_token), has_cookie)
}

pub fn build_cart_cookie_header(state: &AppState, token: &str) -> Result<HeaderValue, AppError> {
    let max_age_secs = GUEST_CART_TTL_DAYS * 86_400;
    let cookie = Cookie::build((state.config.cart_cookie_name(), token))
        .path("/")
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Lax)
        .max_age(CookieDuration::seconds(max_age_secs))
        .build();

    HeaderValue::from_str(&cookie.to_string()).map_err(|_| AppError::Internal)
}

pub fn build_clear_cart_cookie_header(state: &AppState) -> Result<HeaderValue, AppError> {
    let cookie = Cookie::build((state.config.cart_cookie_name(), ""))
        .path("/")
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Lax)
        .max_age(CookieDuration::ZERO)
        .build();

    HeaderValue::from_str(&cookie.to_string()).map_err(|_| AppError::Internal)
}

fn resolve_owner_and_guard_origin(
    state: &AppState,
    method: &Method,
    headers: &HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    allow_header_mobile_guest_create: bool,
) -> Result<(Option<CartOwner>, bool), AppError> {
    if let Some(auth) = opt_auth.0 {
        return Ok((Some(CartOwner::User(auth.user.id)), false));
    }

    let is_bearer_attempt = extract_bearer_token(headers).is_some();
    let header_token = headers
        .get(&X_CART_TOKEN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cookie_token = extract_cookie_token(headers, state.config.cart_cookie_name());
    let has_cart_cookie = cookie_token.is_some();

    let is_unsafe = !matches!(method, &Method::GET | &Method::HEAD | &Method::OPTIONS);
    if is_unsafe {
        let header_only =
            (header_token.is_some() || allow_header_mobile_guest_create || is_bearer_attempt)
                && !has_cart_cookie;
        if !header_only {
            verify_trusted_origin(headers, &state.config.trusted_origins)?;
        }
    }

    let owner = header_token
        .or(cookie_token)
        .map(|raw| CartOwner::GuestHash(hash_session_token(&raw)));

    Ok((
        owner,
        header_only_mode(headers, allow_header_mobile_guest_create, has_cart_cookie),
    ))
}

fn header_only_mode(
    headers: &HeaderMap,
    allow_header_mobile_guest_create: bool,
    has_cart_cookie: bool,
) -> bool {
    let has_x_cart = headers.get(&X_CART_TOKEN).is_some();
    (has_x_cart || allow_header_mobile_guest_create) && !has_cart_cookie
}

#[utoipa::path(
    get,
    path = "/cart",
    tag = "cart",
    responses(
        (status = 200, description = "Current shopping bag repriced from database", body = CartResponse),
        (status = 401, description = "Invalid bearer token", body = ErrorEnvelope)
    )
)]
pub async fn get_cart(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
) -> Result<Response, AppError> {
    let (owner, _) = resolve_owner_and_guard_origin(&state, &method, &headers, opt_auth, false)?;
    let cart = service::get_cart(&state, owner).await?;
    let mut response = (
        StatusCode::OK,
        Json(CartResponse {
            cart,
            guest_cart_token: None,
        }),
    )
        .into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/cart/items",
    tag = "cart",
    request_body = AddCartItemPayload,
    responses(
        (status = 200, description = "Updated shopping bag", body = CartResponse),
        (status = 400, description = "Invalid item or custom size unavailable", body = ErrorEnvelope),
        (status = 403, description = "Origin check failed", body = ErrorEnvelope),
        (status = 404, description = "Variant not found", body = ErrorEnvelope),
        (status = 409, description = "Out of stock or insufficient inventory", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn add_cart_item(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    AppJson(payload): AppJson<AddCartItemPayload>,
) -> Result<Response, AppError> {
    let requested_mobile = payload.client_type == Some(ClientTypeDto::Mobile);
    let (owner, is_header_transport) =
        resolve_owner_and_guard_origin(&state, &method, &headers, opt_auth, requested_mobile)?;

    let res = service::add_item(&state, owner, payload).await?;
    let returned_guest_token = if is_header_transport {
        res.new_guest_token.clone()
    } else {
        None
    };

    let mut response = (
        StatusCode::OK,
        Json(CartResponse {
            cart: res.cart,
            guest_cart_token: returned_guest_token,
        }),
    )
        .into_response();

    if !is_header_transport && let Some(new_token) = res.new_guest_token {
        let cookie_val = build_cart_cookie_header(&state, &new_token)?;
        response.headers_mut().append(SET_COOKIE, cookie_val);
    }

    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/cart/items/{id}",
    tag = "cart",
    params(("id" = Uuid, Path, description = "Cart item ID")),
    request_body = UpdateCartItemPayload,
    responses(
        (status = 200, description = "Updated shopping bag", body = CartResponse),
        (status = 400, description = "Invalid update", body = ErrorEnvelope),
        (status = 403, description = "Origin check failed", body = ErrorEnvelope),
        (status = 404, description = "Cart item not found", body = ErrorEnvelope),
        (status = 409, description = "Insufficient inventory", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_cart_item(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    AppPath(item_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateCartItemPayload>,
) -> Result<Response, AppError> {
    let (owner, _) = resolve_owner_and_guard_origin(&state, &method, &headers, opt_auth, false)?;
    let cart = service::update_item(&state, owner, item_id, payload).await?;
    let mut response = (
        StatusCode::OK,
        Json(CartResponse {
            cart,
            guest_cart_token: None,
        }),
    )
        .into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/cart/items/{id}",
    tag = "cart",
    params(("id" = Uuid, Path, description = "Cart item ID")),
    responses(
        (status = 200, description = "Updated shopping bag", body = CartResponse),
        (status = 403, description = "Origin check failed", body = ErrorEnvelope),
        (status = 404, description = "Cart item not found", body = ErrorEnvelope)
    )
)]
pub async fn delete_cart_item(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    AppPath(item_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    let (owner, _) = resolve_owner_and_guard_origin(&state, &method, &headers, opt_auth, false)?;
    let cart = service::remove_item(&state, owner, item_id).await?;
    let mut response = (
        StatusCode::OK,
        Json(CartResponse {
            cart,
            guest_cart_token: None,
        }),
    )
        .into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/cart",
    tag = "cart",
    responses(
        (status = 200, description = "Empty shopping bag", body = CartResponse),
        (status = 403, description = "Origin check failed", body = ErrorEnvelope)
    )
)]
pub async fn clear_cart(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
) -> Result<Response, AppError> {
    let has_cart_cookie = extract_cookie_token(&headers, state.config.cart_cookie_name()).is_some();
    let (owner, _) = resolve_owner_and_guard_origin(&state, &method, &headers, opt_auth, false)?;
    let cart = service::clear_cart(&state, owner).await?;
    let mut response = (
        StatusCode::OK,
        Json(CartResponse {
            cart,
            guest_cart_token: None,
        }),
    )
        .into_response();
    if has_cart_cookie {
        let clear_val = build_clear_cart_cookie_header(&state)?;
        response.headers_mut().append(SET_COOKIE, clear_val);
    }
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/account/measurements",
    tag = "cart",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Saved custom measurement profiles", body = MeasurementProfilesListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope)
    )
)]
pub async fn list_measurement_profiles(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("profile:read")?;
    let body = service::list_measurement_profiles(&state, auth.user.id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/account/measurements",
    tag = "cart",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateMeasurementProfilePayload,
    responses(
        (status = 201, description = "Saved measurement profile", body = MeasurementProfileResponse),
        (status = 400, description = "Limit reached", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 409, description = "Duplicate label", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_measurement_profile(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<CreateMeasurementProfilePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let body = service::create_measurement_profile(&state, auth.user.id, payload).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/account/measurements/{id}",
    tag = "cart",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Measurement profile ID")),
    responses(
        (status = 204, description = "Deleted measurement profile"),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Profile not found", body = ErrorEnvelope)
    )
)]
pub async fn delete_measurement_profile(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(profile_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    service::delete_measurement_profile(&state, auth.user.id, profile_id).await?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    attach_no_store(&mut response);
    Ok(response)
}
