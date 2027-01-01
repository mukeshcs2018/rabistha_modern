use axum::{
    Json,
    extract::{Query, State},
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
        auth::extractors::{AuthenticatedUser, OptionalAuthenticatedUser},
        cart::{handlers::extract_guest_cart_token, service::CartOwner},
        shipping::{
            dto::{
                AdminShippingOverviewResponse, AdminShippingQuery, BulkUpsertPincodesPayload,
                BulkUpsertPincodesResponse, CreateShippingZonePayload, PincodeRuleResponse,
                ShippingQuotePayload, ShippingQuoteResponse, ShippingSettingsResponse,
                ShippingZoneResponse, UpdateShippingSettingsPayload, UpdateShippingZonePayload,
                UpsertPincodePayload,
            },
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    post,
    path = "/shipping/quote",
    tag = "shipping",
    request_body = ShippingQuotePayload,
    responses(
        (status = 200, description = "Serviceability check and rate quote", body = ShippingQuoteResponse),
        (status = 400, description = "Missing garment or empty bag", body = ErrorEnvelope),
        (status = 404, description = "Variant not found", body = ErrorEnvelope),
        (status = 422, description = "Invalid Indian pincode", body = ErrorEnvelope)
    )
)]
pub async fn quote_shipping(
    State(state): State<AppState>,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    AppJson(payload): AppJson<ShippingQuotePayload>,
) -> Result<Response, AppError> {
    let owner = if let Some(auth) = opt_auth.0 {
        Some(CartOwner::User(auth.user.id))
    } else {
        let (guest_token, _) = extract_guest_cart_token(&headers, &state);
        guest_token.map(|raw| {
            CartOwner::GuestHash(crate::modules::auth::service::hash_session_token(&raw))
        })
    };

    let body = service::quote_shipping(&state, owner, payload).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/shipping",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(AdminShippingQuery),
    responses(
        (status = 200, description = "Shipping configuration, zones, and pincodes", body = AdminShippingOverviewResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_shipping(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<AdminShippingQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:read")?;
    let body = service::get_admin_shipping_overview(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/shipping/settings",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateShippingSettingsPayload,
    responses(
        (status = 200, description = "Updated store shipping settings", body = ShippingSettingsResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_shipping_settings(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<UpdateShippingSettingsPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_shipping_settings(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/shipping/zones",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateShippingZonePayload,
    responses(
        (status = 201, description = "Created shipping zone", body = ShippingZoneResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 409, description = "Duplicate zone code", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_shipping_zone(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<CreateShippingZonePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_zone(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/shipping/zones/{id}",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Shipping zone ID")),
    request_body = UpdateShippingZonePayload,
    responses(
        (status = 200, description = "Updated shipping zone", body = ShippingZoneResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Zone not found", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_shipping_zone(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(zone_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateShippingZonePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_zone(&state, auth.user.id, zone_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    put,
    path = "/admin/shipping/pincodes/{pincode}",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("pincode" = String, Path, description = "6-digit Indian pincode")),
    request_body = UpsertPincodePayload,
    responses(
        (status = 200, description = "Saved pincode serviceability rule", body = PincodeRuleResponse),
        (status = 400, description = "Invalid zone reference", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn upsert_pincode(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(pincode): AppPath<String>,
    AppJson(payload): AppJson<UpsertPincodePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::upsert_pincode(&state, auth.user.id, pincode, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/shipping/pincodes/bulk",
    tag = "shipping-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = BulkUpsertPincodesPayload,
    responses(
        (status = 200, description = "Bulk imported pincode rules", body = BulkUpsertPincodesResponse),
        (status = 400, description = "Empty batch, exceeds limit, or missing zone", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn bulk_upsert_pincodes(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<BulkUpsertPincodesPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("shipping:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::bulk_upsert_pincodes(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
