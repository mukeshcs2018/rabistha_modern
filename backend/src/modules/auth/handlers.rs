use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header::SET_COOKIE},
    response::{IntoResponse, Response},
};
use cookie::{Cookie, SameSite, time::Duration as CookieDuration};

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::AppJson,
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        auth::{
            dto::{
                AuthResponse, GenericMessageResponse, LoginPayload, OtpLoginPayload,
                OtpRequestPayload, PasswordResetConfirmPayload, RevokeSessionsPayload,
                RevokeSessionsResponse, SignupPayload,
            },
            extractors::{AuthTransport, AuthenticatedUser},
            service,
        },
        cart::handlers::{build_clear_cart_cookie_header, extract_guest_cart_token},
    },
    state::AppState,
};

fn build_session_cookie_header(state: &AppState, token: &str) -> Result<HeaderValue, AppError> {
    let max_age_secs =
        i64::try_from(state.config.session_absolute_duration.as_secs()).unwrap_or(30 * 86_400);
    let cookie = Cookie::build((state.config.session_cookie_name(), token))
        .path("/")
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Lax)
        .max_age(CookieDuration::seconds(max_age_secs))
        .build();

    HeaderValue::from_str(&cookie.to_string()).map_err(|_| AppError::Internal)
}

fn build_clear_cookie_header(state: &AppState) -> Result<HeaderValue, AppError> {
    let cookie = Cookie::build((state.config.session_cookie_name(), ""))
        .path("/")
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Lax)
        .max_age(CookieDuration::ZERO)
        .build();

    HeaderValue::from_str(&cookie.to_string()).map_err(|_| AppError::Internal)
}

#[utoipa::path(
    post,
    path = "/auth/otp/request",
    tag = "auth",
    request_body = OtpRequestPayload,
    responses(
        (status = 202, description = "Generic confirmation message", body = GenericMessageResponse),
        (status = 400, description = "Invalid input", body = ErrorEnvelope),
        (status = 403, description = "Human verification failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope),
        (status = 429, description = "Cooldown or daily limit exceeded", body = ErrorEnvelope)
    )
)]
pub async fn otp_request(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    AppJson(payload): AppJson<OtpRequestPayload>,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::request_otp(&state, payload, meta).await?;
    let mut response = (StatusCode::ACCEPTED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/signup",
    tag = "auth",
    request_body = SignupPayload,
    responses(
        (status = 201, description = "Account created and session issued", body = AuthResponse),
        (status = 400, description = "Invalid request", body = ErrorEnvelope),
        (status = 401, description = "Invalid or expired code", body = ErrorEnvelope),
        (status = 403, description = "Human verification failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn signup(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    AppJson(payload): AppJson<SignupPayload>,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let (guest_cart_token, had_cart_cookie) = extract_guest_cart_token(&headers, &state);
    let created = service::signup(&state, payload, meta, guest_cart_token.as_deref()).await?;
    let is_web = created.response.session_token.is_none();

    let mut response = (StatusCode::CREATED, Json(created.response)).into_response();
    if is_web {
        let cookie_val = build_session_cookie_header(&state, &created.raw_token)?;
        response.headers_mut().append(SET_COOKIE, cookie_val);
        if had_cart_cookie {
            let clear_cart = build_clear_cart_cookie_header(&state)?;
            response.headers_mut().append(SET_COOKIE, clear_cart);
        }
    }
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/login",
    tag = "auth",
    request_body = LoginPayload,
    responses(
        (status = 200, description = "Authenticated session issued", body = AuthResponse),
        (status = 401, description = "Invalid credentials", body = ErrorEnvelope),
        (status = 403, description = "Human verification failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    AppJson(payload): AppJson<LoginPayload>,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let (guest_cart_token, had_cart_cookie) = extract_guest_cart_token(&headers, &state);
    let created =
        service::login_with_password(&state, payload, meta, guest_cart_token.as_deref()).await?;
    let is_web = created.response.session_token.is_none();

    let mut response = (StatusCode::OK, Json(created.response)).into_response();
    if is_web {
        let cookie_val = build_session_cookie_header(&state, &created.raw_token)?;
        response.headers_mut().append(SET_COOKIE, cookie_val);
        if had_cart_cookie {
            let clear_cart = build_clear_cart_cookie_header(&state)?;
            response.headers_mut().append(SET_COOKIE, clear_cart);
        }
    }
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/otp/login",
    tag = "auth",
    request_body = OtpLoginPayload,
    responses(
        (status = 200, description = "Authenticated session issued", body = AuthResponse),
        (status = 401, description = "Invalid or expired code", body = ErrorEnvelope),
        (status = 403, description = "Human verification failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn otp_login(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    AppJson(payload): AppJson<OtpLoginPayload>,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let (guest_cart_token, had_cart_cookie) = extract_guest_cart_token(&headers, &state);
    let created =
        service::login_with_otp(&state, payload, meta, guest_cart_token.as_deref()).await?;
    let is_web = created.response.session_token.is_none();

    let mut response = (StatusCode::OK, Json(created.response)).into_response();
    if is_web {
        let cookie_val = build_session_cookie_header(&state, &created.raw_token)?;
        response.headers_mut().append(SET_COOKIE, cookie_val);
        if had_cart_cookie {
            let clear_cart = build_clear_cart_cookie_header(&state)?;
            response.headers_mut().append(SET_COOKIE, clear_cart);
        }
    }
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/password-reset/confirm",
    tag = "auth",
    request_body = PasswordResetConfirmPayload,
    responses(
        (status = 200, description = "Generic reset response", body = GenericMessageResponse),
        (status = 401, description = "Invalid or expired code", body = ErrorEnvelope),
        (status = 403, description = "Human verification failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn password_reset_confirm(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    AppJson(payload): AppJson<PasswordResetConfirmPayload>,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::confirm_password_reset(&state, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/logout",
    tag = "auth",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Session revoked", body = GenericMessageResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check failed", body = ErrorEnvelope)
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::logout(&state, auth.user.id, &auth.token_hash, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    if auth.transport == AuthTransport::Cookie {
        let clear_cookie = build_clear_cookie_header(&state)?;
        response.headers_mut().insert(SET_COOKIE, clear_cookie);
    }
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/auth/sessions/revoke-all",
    tag = "auth",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = RevokeSessionsPayload,
    responses(
        (status = 200, description = "Sessions revoked", body = RevokeSessionsResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope)
    )
)]
pub async fn revoke_all_sessions(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<RevokeSessionsPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::revoke_sessions(
        &state,
        auth.user.id,
        auth.session_id,
        payload.include_current,
        meta,
    )
    .await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    if payload.include_current && auth.transport == AuthTransport::Cookie {
        let clear_cookie = build_clear_cookie_header(&state)?;
        response.headers_mut().insert(SET_COOKIE, clear_cookie);
    }
    attach_no_store(&mut response);
    Ok(response)
}
