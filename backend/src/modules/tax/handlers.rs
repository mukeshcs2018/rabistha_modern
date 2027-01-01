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
        auth::extractors::{AuthenticatedUser, OptionalAuthenticatedUser},
        cart::{handlers::extract_guest_cart_token, service::CartOwner},
        tax::{
            dto::{
                AdminTaxOverviewResponse, CreateTaxRulePayload, TaxPreviewPayload,
                TaxPreviewResponse, TaxRuleResponse, TaxSettingsResponse, UpdateTaxRulePayload,
                UpdateTaxSettingsPayload,
            },
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    post,
    path = "/tax/preview",
    tag = "tax",
    request_body = TaxPreviewPayload,
    responses(
        (status = 200, description = "GST tax breakdown preview for garment or bag", body = TaxPreviewResponse),
        (status = 400, description = "Missing garment or empty bag", body = ErrorEnvelope),
        (status = 404, description = "Variant not found", body = ErrorEnvelope),
        (status = 422, description = "Ambiguous GST price band or invalid destination", body = ErrorEnvelope)
    )
)]
pub async fn preview_tax(
    State(state): State<AppState>,
    headers: HeaderMap,
    opt_auth: OptionalAuthenticatedUser,
    AppJson(payload): AppJson<TaxPreviewPayload>,
) -> Result<Response, AppError> {
    let owner = if let Some(auth) = opt_auth.0 {
        Some(CartOwner::User(auth.user.id))
    } else {
        let (guest_token, _) = extract_guest_cart_token(&headers, &state);
        guest_token.map(|raw| {
            CartOwner::GuestHash(crate::modules::auth::service::hash_session_token(&raw))
        })
    };

    let body = service::preview_tax(&state, owner, payload).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/tax",
    tag = "tax-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Store tax profile and GST rate rules", body = AdminTaxOverviewResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_tax(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("tax:read")?;
    let body = service::get_admin_tax_overview(&state).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/tax/settings",
    tag = "tax-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateTaxSettingsPayload,
    responses(
        (status = 200, description = "Store tax settings updated", body = TaxSettingsResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_tax_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppJson(payload): AppJson<UpdateTaxSettingsPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("tax:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_tax_settings(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/tax/rules",
    tag = "tax-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateTaxRulePayload,
    responses(
        (status = 201, description = "GST tax rule created", body = TaxRuleResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope),
        (status = 409, description = "Rule code already exists", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_tax_rule(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppJson(payload): AppJson<CreateTaxRulePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("tax:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_tax_rule(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/tax/rules/{id}",
    tag = "tax-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Tax rule ID")),
    request_body = UpdateTaxRulePayload,
    responses(
        (status = 200, description = "GST tax rule updated", body = TaxRuleResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing permission", body = ErrorEnvelope),
        (status = 404, description = "Tax rule not found", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_tax_rule(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(rule_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateTaxRulePayload>,
) -> Result<Response, AppError> {
    auth.require_permission("tax:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_tax_rule(&state, auth.user.id, rule_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
