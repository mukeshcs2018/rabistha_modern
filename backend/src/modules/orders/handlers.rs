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
        auth::extractors::AuthenticatedUser,
        orders::{
            dto::{
                AdminOrderDetailResponse, AdminOrdersListResponse, AdminOrdersQuery,
                CancelPaidOrderPayload, CheckoutInitResponse, CheckoutSummaryQuery,
                CheckoutSummaryResponse, CreateCheckoutPayload, OrderResponse, OrdersListQuery,
                OrdersListResponse, UpdateOrderStatusPayload,
            },
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/checkout/summary",
    tag = "orders",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(CheckoutSummaryQuery),
    responses(
        (status = 200, description = "Checkout bag, address, shipping, and GST summary", body = CheckoutSummaryResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope)
    )
)]
pub async fn get_checkout_summary(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<CheckoutSummaryQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:create")?;
    let body = service::get_checkout_summary(&state, auth.user.id, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/checkout",
    tag = "orders",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateCheckoutPayload,
    responses(
        (status = 201, description = "Pending order reserved and Razorpay order created", body = CheckoutInitResponse),
        (status = 200, description = "Idempotent checkout replay", body = CheckoutInitResponse),
        (status = 400, description = "Empty bag or bad request", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Delivery address not found", body = ErrorEnvelope),
        (status = 409, description = "Insufficient stock or checkout conflict", body = ErrorEnvelope),
        (status = 422, description = "Unserviceable pincode or ambiguous GST price", body = ErrorEnvelope),
        (status = 503, description = "Payment gateway unavailable", body = ErrorEnvelope)
    )
)]
pub async fn create_checkout(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppJson(payload): AppJson<CreateCheckoutPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:create")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let (reused, body) =
        service::create_checkout(&state, auth.user.id, &auth.user.email, payload, meta).await?;
    let status = if reused {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut response = (status, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/orders",
    tag = "orders",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(OrdersListQuery),
    responses(
        (status = 200, description = "Customer orders list", body = OrdersListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope)
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<OrdersListQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read_own")?;
    let body = service::list_customer_orders(&state, auth.user.id, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/orders/{id}",
    tag = "orders",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Order ID")),
    responses(
        (status = 200, description = "Order detail with items, invoice, and payment history", body = OrderResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope)
    )
)]
pub async fn get_order_detail(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(order_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read_own")?;
    let body = service::get_customer_order_detail(&state, auth.user.id, &auth.user.email, order_id)
        .await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/orders/{id}/cancel-pending",
    tag = "orders",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Pending Order ID")),
    responses(
        (status = 200, description = "Unpaid pending order cancelled and reserved stock released", body = OrderResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope),
        (status = 409, description = "Order cannot be cancelled", body = ErrorEnvelope)
    )
)]
pub async fn cancel_pending_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(order_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:create")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::cancel_pending_order_for_user(
        &state,
        auth.user.id,
        &auth.user.email,
        order_id,
        meta,
    )
    .await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/orders",
    tag = "orders-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(AdminOrdersQuery),
    responses(
        (status = 200, description = "Paginated orders list and attention counts for operations staff", body = AdminOrdersListResponse),
        (status = 400, description = "Invalid query filter", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_admin_orders(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<AdminOrdersQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read")?;
    let body = service::list_admin_orders(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/orders/{id}",
    tag = "orders-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Order ID")),
    responses(
        (status = 200, description = "Complete admin order detail with customer, refunds, and credit notes", body = AdminOrderDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:read permission", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_order_detail(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(order_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:read")?;
    let body = service::get_admin_order_detail(&state, order_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/orders/{id}/status",
    tag = "orders-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = UpdateOrderStatusPayload,
    responses(
        (status = 200, description = "Order fulfilment status transitioned cleanly", body = AdminOrderDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:write permission", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope),
        (status = 409, description = "Invalid state transition", body = ErrorEnvelope),
        (status = 422, description = "Invalid tracking payload", body = ErrorEnvelope)
    )
)]
pub async fn update_admin_order_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(order_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateOrderStatusPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::update_admin_order_status(&state, auth.user.id, order_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/orders/{id}/cancel",
    tag = "orders-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    params(("id" = Uuid, Path, description = "Paid or Processing Order ID")),
    request_body = CancelPaidOrderPayload,
    responses(
        (status = 200, description = "Order cancelled, optional ready inventory restocked, refund initiated", body = AdminOrderDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Requires orders:write permission", body = ErrorEnvelope),
        (status = 404, description = "Order not found", body = ErrorEnvelope),
        (status = 409, description = "Order state cannot be cancelled", body = ErrorEnvelope),
        (status = 422, description = "Invalid cancellation reason", body = ErrorEnvelope)
    )
)]
pub async fn cancel_paid_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    AppPath(order_id): AppPath<Uuid>,
    AppJson(payload): AppJson<CancelPaidOrderPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("orders:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body =
        service::cancel_paid_order_for_admin(&state, auth.user.id, order_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
