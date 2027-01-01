use axum::{
    Router, error_handling::HandleErrorLayer, extract::DefaultBodyLimit,
    middleware as axum_middleware, response::IntoResponse,
};
use tower::ServiceBuilder;
use tower_http::{catch_panic::CatchPanicLayer, limit::RequestBodyLimitLayer, trace::TraceLayer};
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
    modules::{admin, auth, catalog, users},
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
        (name = "admin", description = "Admin user management, RBAC roles, and audit log")
    )
)]
struct ApiDoc;

fn api_v1_openapi_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(auth::routes::auth_router())
        .merge(users::routes::users_router())
        .merge(catalog::routes::catalog_router())
        .merge(admin::routes::admin_router())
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
    let request_timeout = state.config.request_timeout;

    let (api_v1_routes, _) = api_v1_openapi_router().split_for_parts();
    let api_v1 = api_v1_routes
        .fallback(not_found_handler)
        .method_not_allowed_fallback(method_not_allowed_handler);

    let mut router = Router::new()
        .merge(routes::health_router())
        .nest("/api/v1", api_v1);

    if let Some(extra) = extra_routes {
        router = router.merge(extra);
    }

    router
        .fallback(not_found_handler)
        .method_not_allowed_fallback(method_not_allowed_handler)
        .with_state(state)
        .layer(DefaultBodyLimit::max(body_limit_bytes))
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
                .layer(CatchPanicLayer::custom(handle_panic))
                .layer(RequestBodyLimitLayer::new(body_limit_bytes)),
        )
}

async fn not_found_handler() -> impl IntoResponse {
    AppError::not_found("Route not found.")
}

async fn method_not_allowed_handler() -> impl IntoResponse {
    AppError::MethodNotAllowed
}
