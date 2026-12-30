pub mod client_ip;
pub mod origin;
pub mod request_id;

use std::{any::Any, net::IpAddr, time::Duration};

use axum::{
    BoxError, Json,
    body::Body,
    extract::Request,
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING, USER_AGENT},
    },
    middleware::Next,
    response::{IntoResponse, Response},
};
use tracing::Span;

use crate::{
    error::{AppError, ErrorBody, ErrorEnvelope},
    middleware::{
        client_ip::{OptionalConnectInfo, resolve_client_ip},
        request_id::{OptionalRequestId, ValidatedRequestId},
    },
};

#[derive(Debug, Clone)]
pub struct RequestMeta {
    pub client_ip: Option<IpAddr>,
    pub user_agent: Option<String>,
    pub request_id: Option<String>,
}

#[must_use]
pub fn extract_request_meta(
    headers: &HeaderMap,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    trust_proxy_ip: bool,
) -> RequestMeta {
    let client_ip = resolve_client_ip(headers, connect_info.0.as_ref(), trust_proxy_ip);
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(256).collect());
    let req_id = request_id.0.map(|ValidatedRequestId(id)| id);
    RequestMeta {
        client_ip,
        user_agent,
        request_id: req_id,
    }
}

pub fn attach_no_store(response: &mut Response) {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store, private"));
}

/// Creates an HTTP span containing method, path, and request ID — never query strings or headers.
pub fn make_http_span(request: &Request<Body>) -> Span {
    let request_id = request
        .extensions()
        .get::<ValidatedRequestId>()
        .map_or("-", |id| id.0.as_str());

    tracing::info_span!(
        "http_request",
        request_id = %request_id,
        method = %request.method(),
        path = %request.uri().path(),
    )
}

pub fn on_http_response(response: &Response<Body>, latency: Duration, _span: &Span) {
    let latency_ms = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX);
    tracing::info!(
        status = response.status().as_u16(),
        latency_ms,
        "request completed"
    );
}

pub fn handle_panic(err: Box<dyn Any + Send + 'static>) -> Response {
    let panic_msg = if let Some(s) = err.downcast_ref::<&str>() {
        *s
    } else if let Some(s) = err.downcast_ref::<String>() {
        s.as_str()
    } else {
        "unknown panic payload"
    };

    tracing::error!(panic = %panic_msg, "request handler panicked");
    AppError::Internal.into_response()
}

pub async fn handle_timeout_error(err: BoxError) -> Response {
    if err.is::<tower::timeout::error::Elapsed>() {
        tracing::warn!("request exceeded configured timeout");
        AppError::RequestTimeout.into_response()
    } else {
        tracing::error!(error = %err, "unhandled middleware error");
        AppError::Internal.into_response()
    }
}

/// Ensures any non-JSON framework rejection (such as tower-http 413) returns `AppError` JSON.
pub async fn normalize_framework_errors(req: Request<Body>, next: Next) -> Response {
    let response = next.run(req).await;
    let status = response.status();

    if !(status.is_client_error() || status.is_server_error()) {
        return response;
    }

    let is_json = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("application/json"));

    if is_json {
        return response;
    }

    let mut normalized = match status {
        StatusCode::BAD_REQUEST => AppError::bad_request("Bad request.").into_response(),
        StatusCode::UNAUTHORIZED => {
            AppError::unauthorized("Authentication required.").into_response()
        }
        StatusCode::FORBIDDEN => AppError::forbidden("Forbidden.").into_response(),
        StatusCode::NOT_FOUND => AppError::not_found("Route not found.").into_response(),
        StatusCode::METHOD_NOT_ALLOWED => AppError::MethodNotAllowed.into_response(),
        StatusCode::REQUEST_TIMEOUT => AppError::RequestTimeout.into_response(),
        StatusCode::CONFLICT => AppError::conflict("Conflict.").into_response(),
        StatusCode::PAYLOAD_TOO_LARGE => AppError::PayloadTooLarge.into_response(),
        StatusCode::TOO_MANY_REQUESTS => {
            AppError::too_many_requests("Too many requests.").into_response()
        }
        StatusCode::SERVICE_UNAVAILABLE => {
            AppError::service_unavailable("Service unavailable.").into_response()
        }
        s if s.is_client_error() => {
            let message = s.canonical_reason().unwrap_or("Bad request.").to_owned();
            let body = ErrorEnvelope {
                error: ErrorBody {
                    code: "BAD_REQUEST".to_owned(),
                    message,
                    fields: None,
                },
            };
            (s, Json(body)).into_response()
        }
        _ => AppError::Internal.into_response(),
    };

    let (parts, _) = response.into_parts();
    for (name, value) in &parts.headers {
        if *name == CONTENT_TYPE || *name == CONTENT_LENGTH || *name == TRANSFER_ENCODING {
            continue;
        }
        normalized.headers_mut().append(name.clone(), value.clone());
    }

    normalized
}
