use axum::http::{HeaderMap, Method, header::ORIGIN};
use url::Url;

use crate::error::AppError;

#[must_use]
pub fn is_unsafe_method(method: &Method) -> bool {
    !matches!(method, &Method::GET | &Method::HEAD | &Method::OPTIONS)
}

/// Validates the `Origin` header on cookie-authenticated unsafe requests.
pub fn verify_trusted_origin(
    headers: &HeaderMap,
    trusted_origins: &[String],
) -> Result<(), AppError> {
    let raw_origin = headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| AppError::forbidden("Missing or invalid Origin header."))?;

    let parsed = Url::parse(raw_origin)
        .map_err(|_| AppError::forbidden("Missing or invalid Origin header."))?;
    let normalized = parsed.origin().ascii_serialization();

    if trusted_origins.iter().any(|allowed| allowed == &normalized) {
        Ok(())
    } else {
        Err(AppError::forbidden("Untrusted request Origin."))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn validates_origin_against_trusted_list() {
        let trusted = vec!["http://127.0.0.1:3000".to_owned()];

        let mut headers = HeaderMap::new();
        assert!(verify_trusted_origin(&headers, &trusted).is_err());

        headers.insert(ORIGIN, HeaderValue::from_static("http://127.0.0.1:3000"));
        assert!(verify_trusted_origin(&headers, &trusted).is_ok());

        headers.insert(ORIGIN, HeaderValue::from_static("https://evil.example"));
        assert!(verify_trusted_origin(&headers, &trusted).is_err());
    }
}
