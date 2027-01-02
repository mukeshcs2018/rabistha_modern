use axum::{
    Router,
    error_handling::HandleErrorLayer,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderValue, header},
    middleware::{self as axum_middleware, Next},
    response::IntoResponse,
};
use tower::ServiceBuilder;
use tower_http::{
    catch_panic::CatchPanicLayer, limit::RequestBodyLimitLayer, services::ServeDir,
    trace::TraceLayer,
};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::router::OpenApiRouter;

use crate::{
    error::{AppError, ErrorBody, ErrorEnvelope},
    middleware::{
        handle_panic, handle_timeout_error, make_http_span, normalize_framework_errors,
        on_http_response, request_id::request_id_middleware,
    },
    modules::{
        admin, auth, cart, catalog, media, orders, payments, returns, shipping, tax, users,
        wishlist,
    },
    routes,
    state::AppState,
};

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "cookieAuth",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("__Host-rabistha_session"))),
        );
        components.add_security_scheme(
            "bearerAuth",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some(
                        "Opaque 256-bit mobile session token sent in Authorization: Bearer",
                    ))
                    .build(),
            ),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Rabistha API",
        version = "1.0.0",
        description = "Rabistha e-commerce API v1"
    ),
    modifiers(&SecurityAddon),
    components(schemas(ErrorEnvelope, ErrorBody, catalog::dto::ProductSortDto)),
    tags(
        (name = "auth", description = "Authentication, OTP, and session management"),
        (name = "users", description = "Authenticated user profile and delivery addresses"),
        (name = "catalog", description = "Public storefront categories and products"),
        (name = "catalog-admin", description = "Admin and staff product, variant, and pricing management"),
        (name = "cart", description = "Shopping bag, custom-size measurements, and guest cart merge"),
        (name = "wishlist", description = "Customer saved wishlist products"),
        (name = "shipping", description = "Pincode serviceability and shipping rate quote"),
        (name = "shipping-admin", description = "Admin shipping settings, courier zones, and pincode rules"),
        (name = "tax", description = "GST tax breakdown preview"),
        (name = "tax-admin", description = "Admin store tax settings and effective-dated GST rules"),
        (name = "orders", description = "Checkout reservation and customer orders"),
        (name = "orders-admin", description = "Admin order fulfilment, cancellations, refunds, and credit notes"),
        (name = "payments", description = "Razorpay payment verification, callback, and webhooks"),
        (name = "payments-admin", description = "Admin refund retries and webhook queue diagnostics"),
        (name = "returns", description = "Customer defective/torn returns and private photo uploads"),
        (name = "returns-admin", description = "Admin and staff return moderation and policy settings"),
        (name = "admin", description = "Admin user management, RBAC roles, and audit log")
    )
)]
struct ApiDoc;

fn api_v1_json_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(auth::routes::auth_router())
        .merge(users::routes::users_router())
        .merge(catalog::routes::catalog_router())
        .merge(cart::routes::cart_router())
        .merge(wishlist::routes::wishlist_router())
        .merge(shipping::routes::shipping_router())
        .merge(tax::routes::tax_router())
        .merge(orders::routes::orders_router())
        .merge(payments::routes::payments_router())
        .merge(returns::routes::returns_json_router())
        .merge(media::routes::media_json_router())
        .merge(admin::routes::admin_router())
}

fn api_v1_openapi_router() -> OpenApiRouter<AppState> {
    api_v1_json_router()
        .merge(media::routes::media_upload_router())
        .merge(returns::routes::returns_upload_router())
}

#[must_use]
pub fn openapi_spec() -> utoipa::openapi::OpenApi {
    let (_router, openapi) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api/v1", api_v1_openapi_router())
        .split_for_parts();
    openapi
}

pub fn build_app(state: AppState) -> Router {
    build_app_with_extra_routes(state, None)
}

pub fn build_app_with_extra_routes(
    state: AppState,
    extra_routes: Option<Router<AppState>>,
) -> Router {
    let body_limit_bytes = state.config.body_limit_bytes;
    let media_max_upload_bytes = state.config.media_max_upload_bytes;
    let request_timeout = state.config.request_timeout;

    let (api_json_routes, _) = api_v1_json_router().split_for_parts();
    let (api_upload_routes, _) = media::routes::media_upload_router()
        .merge(returns::routes::returns_upload_router())
        .split_for_parts();

    let api_json_bounded = api_json_routes
        .layer(DefaultBodyLimit::max(body_limit_bytes))
        .layer(RequestBodyLimitLayer::new(body_limit_bytes));

    let api_upload_bounded = api_upload_routes
        .layer(DefaultBodyLimit::max(media_max_upload_bytes))
        .layer(RequestBodyLimitLayer::new(media_max_upload_bytes));

    let api_v1 = api_json_bounded
        .merge(api_upload_bounded)
        .fallback(not_found_handler)
        .method_not_allowed_fallback(method_not_allowed_handler);

    let products_media_dir = state.config.media_root.join("products");
    let media_service = ServeDir::new(products_media_dir);

    let mut standard_router = Router::new().merge(routes::health_router()).nest_service(
        "/media/products",
        Router::new()
            .fallback_service(media_service)
            .layer(axum_middleware::from_fn(attach_media_headers)),
    );

    if let Some(extra) = extra_routes {
        standard_router = standard_router.merge(extra);
    }

    let standard_bounded = standard_router
        .layer(DefaultBodyLimit::max(body_limit_bytes))
        .layer(RequestBodyLimitLayer::new(body_limit_bytes));

    Router::new()
        .merge(standard_bounded)
        .nest("/api/v1", api_v1)
        .fallback(not_found_handler)
        .method_not_allowed_fallback(method_not_allowed_handler)
        .with_state(state)
        .layer(
            ServiceBuilder::new()
                .layer(axum_middleware::from_fn(request_id_middleware))
                .layer(
                    TraceLayer::new_for_http()
                        .make_span_with(make_http_span)
                        .on_request(())
                        .on_response(on_http_response)
                        .on_failure(()),
                )
                .layer(axum_middleware::from_fn(normalize_framework_errors))
                .layer(HandleErrorLayer::new(handle_timeout_error))
                .layer(tower::timeout::TimeoutLayer::new(request_timeout))
                .layer(CatchPanicLayer::custom(handle_panic)),
        )
}

async fn attach_media_headers(req: Request, next: Next) -> axum::response::Response {
    let mut response = next.run(req).await;
    if response.status().is_success() {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        response.headers_mut().insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
    }
    response
}

async fn not_found_handler() -> impl IntoResponse {
    AppError::not_found("Route not found.")
}

async fn method_not_allowed_handler() -> impl IntoResponse {
    AppError::MethodNotAllowed
}
