use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath, AppQuery},
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        admin::{
            dto::{
                AdminUserDetailResponse, AdminUsersListResponse, AuditLogsListResponse,
                BlockUserPayload, ListAdminUsersQuery, ListAuditLogsQuery, SetUserRolesPayload,
            },
            service,
        },
        auth::extractors::AuthenticatedUser,
    },
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/admin/users",
    tag = "admin",
    params(ListAdminUsersQuery),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Paginated user list", body = AdminUsersListResponse),
        (status = 400, description = "Invalid query filter or cursor", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing users:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_users(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppQuery(query): AppQuery<ListAdminUsersQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("users:read")?;
    let body = service::list_users(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/users/{id}",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "User ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "User detail", body = AdminUserDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing users:read permission", body = ErrorEnvelope),
        (status = 404, description = "User not found", body = ErrorEnvelope)
    )
)]
pub async fn get_user(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(user_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("users:read")?;
    let body = service::get_user_detail(&state, user_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/users/{id}/block",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "User ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = BlockUserPayload,
    responses(
        (status = 200, description = "User blocked and sessions revoked", body = AdminUserDetailResponse),
        (status = 400, description = "Invalid action (e.g. self-block)", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing users:block permission", body = ErrorEnvelope),
        (status = 404, description = "User not found", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn block_user(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(user_id): AppPath<Uuid>,
    AppJson(payload): AppJson<BlockUserPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("users:block")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::block_user(&state, auth.user.id, user_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/users/{id}/unblock",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "User ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "User unblocked", body = AdminUserDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing users:block permission", body = ErrorEnvelope),
        (status = 404, description = "User not found", body = ErrorEnvelope)
    )
)]
pub async fn unblock_user(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(user_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("users:block")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::unblock_user(&state, auth.user.id, user_id, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    put,
    path = "/admin/users/{id}/roles",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "User ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = SetUserRolesPayload,
    responses(
        (status = 200, description = "Updated user roles", body = AdminUserDetailResponse),
        (status = 400, description = "Unsafe role transition", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing roles:manage permission", body = ErrorEnvelope),
        (status = 404, description = "User not found", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn set_user_roles(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(user_id): AppPath<Uuid>,
    AppJson(payload): AppJson<SetUserRolesPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("roles:manage")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::set_user_roles(&state, auth.user.id, user_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/audit-logs",
    tag = "admin",
    params(ListAuditLogsQuery),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Paginated security and admin audit log", body = AuditLogsListResponse),
        (status = 400, description = "Invalid query filter or cursor", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing audit_log:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_audit_logs(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppQuery(query): AppQuery<ListAuditLogsQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("audit_log:read")?;
    let body = service::list_audit_logs(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
