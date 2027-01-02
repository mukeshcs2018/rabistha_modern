use axum::{
    Json,
    extract::{Multipart, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    error::AppError,
    extract::{AppJson, AppPath},
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        auth::extractors::AuthenticatedUser,
        media::{
            dto::{
                DeleteProductMediaResponse, ProductMediaListResponse, ProductMediaResponse,
                ReorderProductMediaPayload, UpdateProductMediaPayload, UploadProductMediaForm,
            },
            service::{self, StagedMediaUpload},
        },
    },
    state::AppState,
};

pub(crate) fn map_multipart_error(err: axum::extract::multipart::MultipartError) -> AppError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE
        || err.body_text().to_ascii_lowercase().contains("too large")
    {
        return AppError::PayloadTooLarge;
    }

    let mut source: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(&err);
    while let Some(inner) = source {
        let msg = inner.to_string().to_ascii_lowercase();
        if msg.contains("limit") || msg.contains("too large") {
            return AppError::PayloadTooLarge;
        }
        source = inner.source();
    }

    AppError::bad_request("Malformed multipart form payload.")
}

#[utoipa::path(
    post,
    path = "/admin/products/{id}/media",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Product ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body(content = UploadProductMediaForm, content_type = "multipart/form-data"),
    responses(
        (status = 202, description = "Product photo validated and queued for WebP processing", body = ProductMediaResponse),
        (status = 400, description = "Malformed multipart payload", body = crate::error::ErrorEnvelope),
        (status = 401, description = "Authentication required", body = crate::error::ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = crate::error::ErrorEnvelope),
        (status = 404, description = "Product not found", body = crate::error::ErrorEnvelope),
        (status = 413, description = "Uploaded image exceeds max byte limit", body = crate::error::ErrorEnvelope),
        (status = 422, description = "Invalid image format or dimensions", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn upload_product_media(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
    mut multipart: Multipart,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );

    let max_bytes = state.config.media_max_upload_bytes;
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut color_name: Option<String> = None;
    let mut alt_text = String::new();
    let mut is_primary = false;
    let mut sort_order = 0_i32;

    loop {
        let next = multipart.next_field().await.map_err(map_multipart_error)?;
        let Some(mut field) = next else {
            break;
        };

        let field_name = field.name().unwrap_or_default().to_owned();
        match field_name.as_str() {
            "file" => {
                let mut buf = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(map_multipart_error)? {
                    if buf.len().saturating_add(chunk.len()) > max_bytes {
                        return Err(AppError::PayloadTooLarge);
                    }
                    buf.extend_from_slice(&chunk);
                }
                file_bytes = Some(buf);
            }
            "color_name" => {
                let raw = field.text().await.map_err(map_multipart_error)?;
                color_name = Some(raw);
            }
            "alt_text" => {
                alt_text = field.text().await.map_err(map_multipart_error)?;
            }
            "is_primary" => {
                let raw = field.text().await.map_err(map_multipart_error)?;
                is_primary = matches!(
                    raw.trim().to_ascii_lowercase().as_str(),
                    "true" | "1" | "on"
                );
            }
            "sort_order" => {
                let raw = field.text().await.map_err(map_multipart_error)?;
                if !raw.trim().is_empty() {
                    sort_order = raw
                        .trim()
                        .parse::<i32>()
                        .map_err(|_| AppError::bad_request("sort_order must be an integer."))?;
                }
            }
            _ => {}
        }
    }

    let bytes = file_bytes.ok_or_else(|| AppError::bad_request("Missing 'file' upload field."))?;
    let body = service::enqueue_product_media_upload(
        &state,
        auth.user.id,
        product_id,
        StagedMediaUpload {
            bytes,
            color_name,
            alt_text,
            is_primary,
            sort_order,
        },
        meta,
    )
    .await?;

    let mut response = (StatusCode::ACCEPTED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/media/{media_id}",
    tag = "catalog-admin",
    params(
        ("media_id" = Uuid, Path, description = "Media ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateProductMediaPayload,
    responses(
        (status = 200, description = "Media metadata updated", body = ProductMediaResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = crate::error::ErrorEnvelope),
        (status = 404, description = "Media item not found", body = crate::error::ErrorEnvelope),
        (status = 422, description = "Validation error", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn update_product_media(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(media_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateProductMediaPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_product_media(&state, auth.user.id, media_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    put,
    path = "/admin/products/{id}/media/reorder",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Product ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = ReorderProductMediaPayload,
    responses(
        (status = 200, description = "Media sort order updated", body = ProductMediaListResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = crate::error::ErrorEnvelope),
        (status = 404, description = "Product not found", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn reorder_product_media(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
    AppJson(payload): AppJson<ReorderProductMediaPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::reorder_product_media(&state, auth.user.id, product_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    delete,
    path = "/admin/media/{media_id}",
    tag = "catalog-admin",
    params(
        ("media_id" = Uuid, Path, description = "Media ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Media deleted", body = DeleteProductMediaResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = crate::error::ErrorEnvelope),
        (status = 404, description = "Media item not found", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn delete_product_media(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(media_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::delete_product_media(&state, auth.user.id, media_id, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
