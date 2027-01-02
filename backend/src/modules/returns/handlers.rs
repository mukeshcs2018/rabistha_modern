use axum::{
    Json,
    body::Body,
    extract::{Multipart, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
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
        auth::extractors::AuthenticatedUser,
        media::handlers::map_multipart_error,
        returns::{
            dto::{
                AdminApproveReturnPayload, AdminRejectReturnPayload, AdminReturnsListResponse,
                AdminReturnsQuery, CreateReturnRequestPayload, CustomerReturnsListResponse,
                PresignReturnPhotoPayload, PresignedReturnPhotoResponse, ReturnRequestResponse,
                ReturnSettingsResponse, UpdateReturnSettingsPayload, UploadReturnPhotoForm,
                UploadReturnPhotoResponse,
            },
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/returns/settings",
    tag = "returns",
    responses(
        (status = 200, description = "Active defective/torn return policy window and photo limits", body = ReturnSettingsResponse)
    )
)]
pub async fn get_public_return_settings(
    State(state): State<AppState>,
) -> Result<Response, AppError> {
    let body = service::get_return_settings(&state).await?;
    Ok((StatusCode::OK, Json(body)).into_response())
}

#[utoipa::path(
    post,
    path = "/returns/photos/presign",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    request_body = PresignReturnPhotoPayload,
    responses(
        (status = 201, description = "Short-lived Cloudflare R2 presigned PUT URL with signed Content-Type and Content-Length", body = PresignedReturnPhotoResponse),
        (status = 400, description = "Presigned mode inactive or invalid input", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Delivered order not found", body = ErrorEnvelope),
        (status = 422, description = "Unsupported file type or expired return window", body = ErrorEnvelope)
    )
)]
pub async fn presign_return_photo(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<PresignReturnPhotoPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:create_own")?;
    let body = service::presign_return_photo(&state, auth.user.id, payload).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/returns/photos",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    request_body(content = UploadReturnPhotoForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "Evidence photo sanitized to EXIF-stripped WebP in private storage", body = UploadReturnPhotoResponse),
        (status = 400, description = "Malformed upload", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 413, description = "Evidence photo exceeds 10 MiB limit", body = ErrorEnvelope),
        (status = 422, description = "Invalid image or return window expired", body = ErrorEnvelope)
    )
)]
pub async fn upload_return_photo(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    mut multipart: Multipart,
) -> Result<Response, AppError> {
    auth.require_permission("returns:create_own")?;

    let mut order_id: Option<Uuid> = None;
    let mut file_bytes: Option<Vec<u8>> = None;

    loop {
        let next = multipart.next_field().await.map_err(map_multipart_error)?;
        let Some(field) = next else {
            break;
        };
        let name = field.name().unwrap_or_default().to_owned();
        if name == "order_id" {
            let text = field.text().await.map_err(map_multipart_error)?;
            order_id = Uuid::parse_str(text.trim()).ok();
        } else if name == "file" {
            let bytes = field.bytes().await.map_err(map_multipart_error)?;
            if bytes.len() > service::MAX_RETURN_PHOTO_BYTES {
                return Err(AppError::PayloadTooLarge);
            }
            file_bytes = Some(bytes.to_vec());
        }
    }

    let order_id =
        order_id.ok_or_else(|| AppError::bad_request("Missing or invalid order_id field."))?;
    let bytes = file_bytes.ok_or_else(|| AppError::bad_request("Missing file field."))?;

    let body = service::upload_local_return_photo(&state, auth.user.id, order_id, bytes).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/orders/{id}/returns",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "Delivered Order ID")),
    request_body = CreateReturnRequestPayload,
    responses(
        (status = 201, description = "Defective/torn return request submitted", body = ReturnRequestResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope),
        (status = 409, description = "Order not delivered or quantity already returned", body = ErrorEnvelope),
        (status = 422, description = "Invalid reason, missing photos, or expired return window", body = ErrorEnvelope)
    )
)]
pub async fn create_return_request(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(order_id): AppPath<Uuid>,
    AppJson(payload): AppJson<CreateReturnRequestPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:create_own")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::create_return_request(&state, auth.user.id, order_id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/returns",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    responses(
        (status = 200, description = "Customer's return requests", body = CustomerReturnsListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope)
    )
)]
pub async fn list_customer_returns(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read_own")?;
    let body = service::list_customer_returns(&state, auth.user.id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/returns/{id}",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "Return Request ID")),
    responses(
        (status = 200, description = "Customer return request detail and evidence photo links", body = ReturnRequestResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Return request not found", body = ErrorEnvelope)
    )
)]
pub async fn get_customer_return_detail(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(return_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read_own")?;
    let body = service::get_customer_return_detail(&state, auth.user.id, return_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/returns/{id}/photos/{photo_id}",
    tag = "returns",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(
        ("id" = Uuid, Path, description = "Return Request ID"),
        ("photo_id" = Uuid, Path, description = "Evidence Photo ID")
    ),
    responses(
        (status = 200, description = "Authorized private evidence photo stream"),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Photo not found or unauthorized", body = ErrorEnvelope)
    )
)]
pub async fn stream_return_photo(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath((return_id, photo_id)): AppPath<(Uuid, Uuid)>,
) -> Result<Response, AppError> {
    let can_read_any = auth.user.permissions.iter().any(|p| p == "returns:read");
    if !can_read_any {
        auth.require_permission("orders:read_own")?;
    }
    let obj = service::get_authorized_return_photo(
        &state,
        auth.user.id,
        can_read_any,
        return_id,
        photo_id,
    )
    .await?;

    let ct = HeaderValue::from_str(&obj.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let mut response = (StatusCode::OK, Body::from(obj.bytes)).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, ct);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/returns/settings",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    responses(
        (status = 200, description = "Admin return policy settings", body = ReturnSettingsResponse),
        (status = 403, description = "Requires returns:read permission", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_return_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("returns:read")?;
    let body = service::get_return_settings(&state).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    put,
    path = "/admin/returns/settings",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    request_body = UpdateReturnSettingsPayload,
    responses(
        (status = 200, description = "Return window settings updated", body = ReturnSettingsResponse),
        (status = 403, description = "Requires returns:moderate permission", body = ErrorEnvelope),
        (status = 422, description = "Invalid settings", body = ErrorEnvelope)
    )
)]
pub async fn update_admin_return_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppJson(payload): AppJson<UpdateReturnSettingsPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:moderate")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_return_settings(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/returns",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(AdminReturnsQuery),
    responses(
        (status = 200, description = "Paginated return requests for staff moderation", body = AdminReturnsListResponse),
        (status = 403, description = "Requires returns:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_admin_returns(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<AdminReturnsQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:read")?;
    let body = service::list_admin_returns(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/returns/{id}",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "Return Request ID")),
    responses(
        (status = 200, description = "Return request detail with private photo evidence", body = ReturnRequestResponse),
        (status = 403, description = "Requires returns:read permission", body = ErrorEnvelope),
        (status = 404, description = "Return request not found", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_return_detail(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(return_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:read")?;
    let body = service::get_admin_return_detail(&state, return_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/returns/{id}/approve",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "Return Request ID")),
    request_body = AdminApproveReturnPayload,
    responses(
        (status = 200, description = "Return approved, optional ready stock restocked, Razorpay refund and Credit Note issued", body = ReturnRequestResponse),
        (status = 403, description = "Requires returns:moderate permission", body = ErrorEnvelope),
        (status = 404, description = "Return request not found", body = ErrorEnvelope),
        (status = 409, description = "Return already decided or refund conflict", body = ErrorEnvelope),
        (status = 422, description = "Invalid approval input", body = ErrorEnvelope)
    )
)]
pub async fn approve_admin_return(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(return_id): AppPath<Uuid>,
    AppJson(payload): AppJson<AdminApproveReturnPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:moderate")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::approve_return_request(&state, auth.user.id, return_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/returns/{id}/reject",
    tag = "returns-admin",
    security(("cookieAuth" = []), ("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "Return Request ID")),
    request_body = AdminRejectReturnPayload,
    responses(
        (status = 200, description = "Return rejected with mandatory reason and customer notified", body = ReturnRequestResponse),
        (status = 403, description = "Requires returns:moderate permission", body = ErrorEnvelope),
        (status = 404, description = "Return request not found", body = ErrorEnvelope),
        (status = 409, description = "Return already decided", body = ErrorEnvelope)
    )
)]
pub async fn reject_admin_return(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(return_id): AppPath<Uuid>,
    AppJson(payload): AppJson<AdminRejectReturnPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("returns:moderate")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::reject_return_request(&state, auth.user.id, return_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
