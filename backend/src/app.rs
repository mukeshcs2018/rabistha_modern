use axum::{
    Router, error_handling::HandleErrorLayer, extract::DefaultBodyLimit,
    middleware as axum_middleware, response::IntoResponse,
};
use tower::ServiceBuilder;
use tower_http::{catch_panic::CatchPanicLayer, limit::RequestBodyLimitLayer, trace::TraceLayer};

use crate::{
    error::AppError,
    middleware::{
        handle_panic, handle_timeout_error, make_http_span, normalize_framework_errors,
        on_http_response, request_id::request_id_middleware,
    },
    routes,
    state::AppState,
};

pub fn build_app(state: AppState) -> Router {
    build_app_with_extra_routes(state, None)
}

pub fn build_app_with_extra_routes(
    state: AppState,
    extra_routes: Option<Router<AppState>>,
) -> Router {
    let body_limit_bytes = state.config.body_limit_bytes;
    let request_timeout = state.config.request_timeout;

    let api_v1 = Router::new()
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
