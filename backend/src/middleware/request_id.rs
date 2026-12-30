use axum::{
    body::Body,
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use tower_http::request_id::RequestId;
use uuid::Uuid;

pub const X_REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const MAX_REQUEST_ID_LEN: usize = 64;

/// Extension holding the validated or generated request ID for the current request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedRequestId(pub String);

/// Accepts incoming request IDs only when short (1..=64 bytes), ASCII-safe, and non-trivial.
#[must_use]
pub fn is_valid_request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_REQUEST_ID_LEN
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && value.bytes().any(|b| b.is_ascii_alphanumeric())
}

pub async fn request_id_middleware(mut req: Request<Body>, next: Next) -> Response {
    let request_id = req
        .headers()
        .get(&X_REQUEST_ID_HEADER)
        .and_then(|raw| raw.to_str().ok())
        .filter(|value| is_valid_request_id(value))
        .map_or_else(|| Uuid::new_v4().to_string(), ToOwned::to_owned);

    if let Ok(header_value) = HeaderValue::from_str(&request_id) {
        req.headers_mut()
            .insert(X_REQUEST_ID_HEADER.clone(), header_value.clone());
        req.extensions_mut()
            .insert(RequestId::new(header_value.clone()));
        req.extensions_mut().insert(ValidatedRequestId(request_id));

        let mut response = next.run(req).await;
        response
            .headers_mut()
            .insert(X_REQUEST_ID_HEADER.clone(), header_value);
        response
    } else {
        next.run(req).await
    }
}

#[cfg(test)]
mod tests {
    use super::is_valid_request_id;

    #[test]
    fn accepts_short_safe_ids() {
        assert!(is_valid_request_id("req-123_abc.01"));
        assert!(is_valid_request_id("550e8400-e29b-41d4-a716-446655440000"));
        assert!(is_valid_request_id("a"));
        assert!(is_valid_request_id(&"x".repeat(64)));
    }

    #[test]
    fn rejects_long_or_unsafe_ids() {
        assert!(!is_valid_request_id(""));
        assert!(!is_valid_request_id("..."));
        assert!(!is_valid_request_id("---"));
        assert!(!is_valid_request_id(&"x".repeat(65)));
        assert!(!is_valid_request_id("bad id"));
        assert!(!is_valid_request_id("bad/id"));
        assert!(!is_valid_request_id("bad\nid"));
        assert!(!is_valid_request_id("<script>"));
    }
}
