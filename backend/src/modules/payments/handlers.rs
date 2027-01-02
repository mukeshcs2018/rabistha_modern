use apalis::prelude::TaskSink;
use axum::{
    Form, Json,
    body::to_bytes,
    extract::{Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header::LOCATION},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath},
    jobs::{ProcessRazorpayWebhookJob, build_webhook_storage},
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        auth::extractors::AuthenticatedUser,
        payments::{
            dto::{
                AdminRefundResponse, AdminWebhookEventsQuery, AdminWebhookEventsResponse,
                AdminWebhookRetryResponse, CreateAdminRefundPayload, PaymentVerificationResponse,
                VerifyPaymentPayload, WebhookAckResponse,
            },
            repo, service,
        },
    },
    state::AppState,
};

#[derive(Debug, Deserialize, ToSchema)]
pub struct RazorpayRedirectForm {
    #[serde(default)]
    pub razorpay_order_id: Option<String>,
    #[serde(default)]
    pub razorpay_payment_id: Option<String>,
    #[serde(default)]
    pub razorpay_signature: Option<String>,
}

#[utoipa::path(
    post,
    path = "/checkout/verify",
    tag = "payments",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = VerifyPaymentPayload,
    responses(
        (status = 200, description = "Payment verified against Razorpay signature and gateway status", body = PaymentVerificationResponse),
        (status = 400, description = "Invalid signature or payment mismatch", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope)
    )
)]
pub async fn verify_payment(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppJson(payload): AppJson<VerifyPaymentPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:create")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::verify_checkout_payment(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/checkout/razorpay/callback",
    tag = "payments",
    request_body(content = RazorpayRedirectForm, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 303, description = "Redirects browser cleanly to order confirmation or checkout")
    )
)]
pub async fn razorpay_callback_redirect(
    State(state): State<AppState>,
    Form(form): Form<RazorpayRedirectForm>,
) -> Result<Response, AppError> {
    // Redirect callback intentionally omits cookie & Origin checks and trusts only the Razorpay HMAC signature.
    let target = service::handle_razorpay_callback_redirect(
        &state,
        form.razorpay_order_id.as_deref(),
        form.razorpay_payment_id.as_deref(),
        form.razorpay_signature.as_deref(),
    )
    .await;

    let location = HeaderValue::from_str(&target).map_err(|_| AppError::Internal)?;
    let mut response = (StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/webhooks/razorpay",
    tag = "payments",
    request_body(content = serde_json::Value, content_type = "application/json"),
    responses(
        (status = 200, description = "Webhook signature verified and queued", body = WebhookAckResponse),
        (status = 400, description = "Missing event ID or invalid payload", body = ErrorEnvelope),
        (status = 401, description = "Invalid webhook signature", body = ErrorEnvelope)
    )
)]
pub async fn razorpay_webhook(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, AppError> {
    let (parts, body) = req.into_parts();
    let headers = parts.headers;

    let signature = headers
        .get("x-razorpay-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::unauthorized("Missing X-Razorpay-Signature header."))?
        .to_owned();

    let event_id = headers
        .get("x-razorpay-event-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("Missing x-razorpay-event-id header."))?
        .to_owned();

    let raw_body = to_bytes(body, state.config.body_limit_bytes)
        .await
        .map_err(|_| AppError::PayloadTooLarge)?;

    let sig_valid = state
        .payment_gateway
        .verify_webhook_signature(&raw_body, &signature)?;
    if !sig_valid {
        return Err(AppError::unauthorized(
            "Invalid Razorpay webhook signature.",
        ));
    }

    let payload: serde_json::Value = serde_json::from_slice(&raw_body)
        .map_err(|_| AppError::bad_request("Invalid JSON webhook body."))?;
    let event_type = payload
        .get("event")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("Missing webhook event type."))?
        .to_owned();

    let inserted =
        repo::insert_webhook_event_if_new(&state.db, &event_id, &event_type, &payload, true)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to store Razorpay webhook event");
                AppError::Internal
            })?;

    let duplicate = inserted.is_none();
    if let Some(webhook_event_id) = inserted {
        let mut storage = build_webhook_storage(&state.db);
        storage
            .push(ProcessRazorpayWebhookJob { webhook_event_id })
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to enqueue Razorpay webhook job");
                AppError::Internal
            })?;
    }

    Ok((
        StatusCode::OK,
        Json(WebhookAckResponse {
            accepted: true,
            duplicate,
            event_id,
        }),
    )
        .into_response())
}

#[utoipa::path(
    post,
    path = "/admin/orders/{id}/refunds",
    tag = "orders-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = CreateAdminRefundPayload,
    responses(
        (status = 200, description = "Refund created via Razorpay and GST credit note issued when settled", body = AdminRefundResponse),
        (status = 400, description = "Invalid refund parameters", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:write permission", body = ErrorEnvelope),
        (status = 404, description = "Order or item not found", body = ErrorEnvelope),
        (status = 409, description = "Refund amount or quantity exceeds refundable limit", body = ErrorEnvelope)
    )
)]
pub async fn create_admin_refund(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(order_id): AppPath<Uuid>,
    AppJson(payload): AppJson<CreateAdminRefundPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_admin_refund(&state, auth.user.id, order_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/refunds/{id}/retry",
    tag = "payments-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Refund ID")),
    responses(
        (status = 200, description = "Checked Razorpay refunds and retried if not already processed", body = AdminRefundResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:write permission", body = ErrorEnvelope),
        (status = 404, description = "Refund record not found", body = ErrorEnvelope)
    )
)]
pub async fn retry_admin_refund(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(refund_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::retry_admin_refund(&state, auth.user.id, refund_id, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/payments/webhooks",
    tag = "payments-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(AdminWebhookEventsQuery),
    responses(
        (status = 200, description = "Recent Razorpay webhook deliveries for ops diagnostics", body = AdminWebhookEventsResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_admin_webhook_events(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<AdminWebhookEventsQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read")?;
    let body = service::list_admin_webhook_events(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/payments/webhooks/{id}/retry",
    tag = "payments-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Webhook Event ID")),
    responses(
        (status = 200, description = "Re-queued failed Razorpay webhook event", body = AdminWebhookRetryResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:write permission", body = ErrorEnvelope),
        (status = 404, description = "Webhook event not found", body = ErrorEnvelope)
    )
)]
pub async fn retry_admin_webhook_event(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(webhook_event_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::retry_admin_webhook_event(&state, auth.user.id, webhook_event_id, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
