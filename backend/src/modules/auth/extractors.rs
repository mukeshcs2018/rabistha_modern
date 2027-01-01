use axum::{
    extract::{FromRef, FromRequestParts},
    http::{
        HeaderMap,
        header::{AUTHORIZATION, COOKIE},
        request::Parts,
    },
};
use cookie::Cookie;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    error::AppError,
    middleware::origin::{is_unsafe_method, verify_trusted_origin},
    modules::auth::{dto::AuthUserDto, repo, service::hash_session_token},
    state::AppState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthTransport {
    Cookie,
    Bearer,
}

impl AuthTransport {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Cookie => "web",
            Self::Bearer => "mobile",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub session_id: Uuid,
    pub token_hash: [u8; 32],
    pub transport: AuthTransport,
    pub user: AuthUserDto,
}

#[derive(Debug, Clone)]
pub struct OptionalAuthenticatedUser(pub Option<AuthenticatedUser>);

impl AuthenticatedUser {
    #[must_use]
    pub fn has_permission(&self, permission: &str) -> bool {
        self.user.permissions.iter().any(|p| p == permission)
    }

    pub fn require_permission(&self, permission: &str) -> Result<(), AppError> {
        if self.has_permission(permission) {
            Ok(())
        } else {
            Err(AppError::forbidden("Missing required permission."))
        }
    }
}

async fn authenticate_request(
    parts: &Parts,
    app_state: &AppState,
    allow_stale_cookie: bool,
) -> Result<Option<AuthenticatedUser>, AppError> {
    let cookie_name = app_state.config.session_cookie_name();

    let bearer_token = extract_bearer_token(&parts.headers);
    let cookie_token = extract_cookie_token(&parts.headers, cookie_name);

    let (raw_token, transport) = match (bearer_token, cookie_token) {
        (Some(token), _) => (token, AuthTransport::Bearer),
        (None, Some(token)) => (token, AuthTransport::Cookie),
        (None, None) => return Ok(None),
    };

    if transport == AuthTransport::Cookie && is_unsafe_method(&parts.method) {
        verify_trusted_origin(&parts.headers, &app_state.config.trusted_origins)?;
    }

    let token_hash = hash_session_token(&raw_token);
    let Some(row) = repo::find_session_with_user(&app_state.db, &token_hash)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lookup session");
            AppError::Internal
        })?
    else {
        if allow_stale_cookie && transport == AuthTransport::Cookie {
            return Ok(None);
        }
        return Err(AppError::unauthorized("Authentication required."));
    };

    if row.client_type != transport.as_db_str() {
        if allow_stale_cookie && transport == AuthTransport::Cookie {
            return Ok(None);
        }
        return Err(AppError::unauthorized("Authentication required."));
    }

    let now = OffsetDateTime::now_utc();
    if now >= row.expires_at || now >= row.idle_expires_at {
        let _ = repo::delete_session_by_hash(&app_state.db, &token_hash).await;
        if allow_stale_cookie && transport == AuthTransport::Cookie {
            return Ok(None);
        }
        return Err(AppError::unauthorized("Session expired."));
    }

    if !row.is_active || row.blocked_at.is_some() {
        let _ = repo::delete_all_user_sessions(&app_state.db, row.user_id).await;
        return Err(AppError::forbidden("Account is disabled."));
    }

    let idle_delta = TimeDuration::try_from(app_state.config.session_idle_duration)
        .map_err(|_| AppError::Internal)?;
    let new_idle_expires_at = (now + idle_delta).min(row.expires_at);
    repo::touch_session(&app_state.db, row.session_id, new_idle_expires_at)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to slide session expiry");
            AppError::Internal
        })?;

    let roles = repo::list_user_roles(&app_state.db, row.user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user roles");
            AppError::Internal
        })?;
    let permissions = repo::list_user_permissions(&app_state.db, row.user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user permissions");
            AppError::Internal
        })?;

    Ok(Some(AuthenticatedUser {
        session_id: row.session_id,
        token_hash,
        transport,
        user: AuthUserDto {
            id: row.user_id,
            email: row.email,
            full_name: row.full_name,
            email_verified: row.email_verified_at.is_some(),
            roles,
            permissions,
        },
    }))
}

impl<S> FromRequestParts<S> for AuthenticatedUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        authenticate_request(parts, &app_state, false)
            .await?
            .ok_or_else(|| AppError::unauthorized("Authentication required."))
    }
}

impl<S> FromRequestParts<S> for OptionalAuthenticatedUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let user = authenticate_request(parts, &app_state, true).await?;
        Ok(Self(user))
    }
}

#[must_use]
pub fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))?
        .trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

#[must_use]
pub fn extract_cookie_token(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    for header_val in headers.get_all(COOKIE) {
        let Ok(raw) = header_val.to_str() else {
            continue;
        };
        for parsed in Cookie::split_parse(raw).flatten() {
            if parsed.name() == cookie_name {
                let value = parsed.value().trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}
