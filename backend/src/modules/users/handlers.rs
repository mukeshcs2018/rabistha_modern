use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath},
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        auth::{
            dto::{GenericMessageResponse, MeResponse},
            extractors::AuthenticatedUser,
        },
        users::{
            dto::{
                AddressResponse, AddressesListResponse, CreateAddressPayload, UpdateAddressPayload,
                UpdateMePayload,
            },
            service,
        },
    },
    state::AppState,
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
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/me",
    tag = "users",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateMePayload,
    responses(
        (status = 200, description = "Updated profile", body = MeResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_me(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<UpdateMePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_me(&state, auth.user, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/addresses",
    tag = "users",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Saved delivery addresses", body = AddressesListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope)
    )
)]
pub async fn list_addresses(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("profile:read")?;
    let body = service::list_addresses(&state, auth.user.id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/addresses",
    tag = "users",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateAddressPayload,
    responses(
        (status = 201, description = "Created delivery address", body = AddressResponse),
        (status = 400, description = "Invalid input or limit reached", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_address(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<CreateAddressPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_address(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/addresses/{id}",
    tag = "users",
    params(
        ("id" = Uuid, Path, description = "Address ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateAddressPayload,
    responses(
        (status = 200, description = "Updated delivery address", body = AddressResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Address not found", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_address(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(address_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateAddressPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_address(&state, auth.user.id, address_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/addresses/{id}",
    tag = "users",
    params(
        ("id" = Uuid, Path, description = "Address ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Deleted delivery address", body = GenericMessageResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Address not found", body = ErrorEnvelope)
    )
)]
pub async fn delete_address(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(address_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("profile:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::delete_address(&state, auth.user.id, address_id, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
