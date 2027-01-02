#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::BTreeMap,
    io,
    net::{IpAddr, Ipv4Addr, TcpListener},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::{get, post},
};
use http_body_util::BodyExt;
use serde::Deserialize;
use serde_json::Value;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, build_app_with_extra_routes},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppQuery},
    state::{AppState, create_lazy_pool},
};

fn test_config(database_url: String) -> Config {
    Config {
        app_env: AppEnv::Development,
        api_host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        api_port: 8080,
        database_url,
        db_max_connections: 5,
        db_acquire_timeout: Duration::from_millis(100),
        request_timeout: Duration::from_millis(300),
        body_limit_bytes: 64,
        log_format: LogFormat::Json,
        rust_log: "info,rabistha_backend=debug,tower_http=info".to_owned(),
        otp_hmac_secret: vec![b's'; 32],
        totp_encryption_key: [7_u8; 32],
        session_idle_duration: Duration::from_secs(60 * 60),
        session_absolute_duration: Duration::from_secs(30 * 86_400),
        cookie_secure: false,
        trusted_origins: vec!["http://localhost:5173".to_owned()],
        trust_proxy_ip: false,
        turnstile_mode: TurnstileMode::DevBypass,
        turnstile_secret_key: None,
        email_mode: EmailMode::DevLog,
        password_hash_concurrency: 1,
        media_root: std::env::temp_dir().join("rabistha-test-media"),
        media_max_upload_bytes: 15_728_640,
        media_max_pixels: 40_000_000,
        vips_block_untrusted: true,
        razorpay_mode: RazorpayMode::Unconfigured,
        razorpay_key_id: None,
        razorpay_key_secret: None,
        razorpay_webhook_secret: None,
        r2_mode: rabistha_backend::config::R2Mode::Local,
        private_media_root: std::env::temp_dir().join("rabistha-test-private-media"),
        r2_endpoint: None,
        r2_bucket: None,
        r2_access_key_id: None,
        r2_secret_access_key: None,
    }
}

fn unused_local_database_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().expect("read local addr").port();
    drop(listener);
    format!("postgres://rabistha:secret_pw@127.0.0.1:{port}/rabistha_test")
}

async fn read_json_error(
    response: axum::response::Response,
) -> (StatusCode, Option<String>, ErrorEnvelope) {
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    assert!(
        content_type.starts_with("application/json"),
        "expected JSON content-type for status {status}, got '{content_type}'"
    );

    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes();
    let raw: Value = serde_json::from_slice(&bytes).expect("valid JSON response body");
    assert!(
        raw.get("error").and_then(|e| e.get("fields")).is_some(),
        "standard error envelope must include error.fields: {raw}"
    );
    let envelope: ErrorEnvelope = serde_json::from_value(raw).expect("matches ErrorEnvelope");
    (status, request_id, envelope)
}

#[derive(Deserialize)]
struct SamplePayload {
    count: u32,
    name: String,
}

#[derive(Deserialize)]
struct SampleQuery {
    page: u32,
}

async fn sample_json_handler(
    AppQuery(query): AppQuery<SampleQuery>,
    AppJson(payload): AppJson<SamplePayload>,
) -> Result<Json<Value>, AppError> {
    if payload.name.trim().is_empty() {
        let mut fields = BTreeMap::new();
        fields.insert("name".to_owned(), vec!["must not be blank".to_owned()]);
        return Err(AppError::validation("Validation failed.", fields));
    }
    Ok(Json(serde_json::json!({
        "page": query.page,
        "count": payload.count
    })))
}

async fn slow_handler() -> &'static str {
    tokio::time::sleep(Duration::from_millis(500)).await;
    "too late"
}

async fn panic_handler() -> &'static str {
    panic!("sensitive internal panic detail should never leak");
}

async fn plain_401_handler() -> impl axum::response::IntoResponse {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
        "unauthorized",
    )
}

async fn plain_403_handler() -> impl axum::response::IntoResponse {
    (StatusCode::FORBIDDEN, "forbidden")
}

async fn plain_409_handler() -> impl axum::response::IntoResponse {
    (StatusCode::CONFLICT, "conflict")
}

async fn plain_429_handler() -> impl axum::response::IntoResponse {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, "60")],
        "rate limited",
    )
}

async fn plain_415_handler() -> impl axum::response::IntoResponse {
    (
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        [(header::ACCEPT, "application/json")],
        "unsupported media type",
    )
}

fn extra_test_routes() -> Router<AppState> {
    Router::new()
        .route("/test/input", post(sample_json_handler))
        .route("/test/slow", get(slow_handler))
        .route("/test/panic", get(panic_handler))
        .route("/test/plain-401", get(plain_401_handler))
        .route("/test/plain-403", get(plain_403_handler))
        .route("/test/plain-409", get(plain_409_handler))
        .route("/test/plain-429", get(plain_429_handler))
        .route("/test/plain-415", get(plain_415_handler))
}

#[tokio::test]
async fn health_live_succeeds_and_ready_fails_when_postgres_is_down() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).expect("lazy pool creation must not connect immediately");
    let app = build_app(AppState::from_config(db, config).unwrap());

    let live_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(live_res.status(), StatusCode::OK);
    let live_req_id = live_res
        .headers()
        .get("x-request-id")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(Uuid::parse_str(&live_req_id).is_ok());

    let live_bytes = live_res.into_body().collect().await.unwrap().to_bytes();
    let live_json: Value = serde_json::from_slice(&live_bytes).unwrap();
    assert_eq!(live_json, serde_json::json!({ "status": "ok" }));

    let ready_res = app
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, req_id, err) = read_json_error(ready_res).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "SERVICE_UNAVAILABLE");
    assert_eq!(err.error.message, "Database is not ready.");
    assert!(!err.error.message.contains("127.0.0.1"));
    assert!(!err.error.message.contains("secret_pw"));
}

#[tokio::test]
async fn health_ready_succeeds_against_real_postgres() {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to verify /health/ready against real PostgreSQL");

    let config = test_config(database_url);
    let db = create_lazy_pool(&config).expect("valid DATABASE_URL");
    let app = build_app(AppState::from_config(db.clone(), config).unwrap());

    let response = app
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "status": "ready",
            "checks": { "database": "ok" }
        })
    );

    db.close().await;
}

#[tokio::test]
async fn request_id_accepts_short_safe_and_replaces_unsafe_or_long_ids() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app(AppState::from_config(db, config).unwrap());

    // 1. Valid short safe ID is preserved
    let res_valid = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .header("x-request-id", "client-req_01.a")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res_valid.headers().get("x-request-id").unwrap(),
        "client-req_01.a"
    );

    // 2. Too long (> 64 chars) is replaced with a UUID
    let long_id = "a".repeat(65);
    let res_long = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .header("x-request-id", long_id.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let returned_long = res_long
        .headers()
        .get("x-request-id")
        .unwrap()
        .to_str()
        .unwrap();
    assert_ne!(returned_long, long_id);
    assert!(Uuid::parse_str(returned_long).is_ok());

    // 3. Unsafe characters are replaced with a UUID
    for unsafe_id in ["bad id", "bad/id", "<script>", "..."] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health/live")
                    .header("x-request-id", unsafe_id)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let returned = res.headers().get("x-request-id").unwrap().to_str().unwrap();
        assert_ne!(returned, unsafe_id);
        assert!(Uuid::parse_str(returned).is_ok());
    }
}

#[derive(Clone, Default)]
struct BufferWriter {
    buf: Arc<Mutex<Vec<u8>>>,
}

impl io::Write for BufferWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buf.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for BufferWriter {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn global_log_writer() -> &'static BufferWriter {
    static LOG_WRITER: OnceLock<BufferWriter> = OnceLock::new();
    LOG_WRITER.get_or_init(|| {
        let writer = BufferWriter::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(writer.clone())
            .json()
            .with_max_level(tracing::Level::INFO)
            .finish();
        let _ = tracing::subscriber::set_global_default(subscriber);
        writer
    })
}

#[tokio::test]
async fn structured_logs_never_record_query_strings() {
    let writer = global_log_writer();
    let start_offset = writer.buf.lock().unwrap().len();

    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app(AppState::from_config(db, config).unwrap());

    let res = app
        .oneshot(
            Request::builder()
                .uri("/health/live?secret_token=top_secret_987&otp=654321")
                .header("x-request-id", "log-check-01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let captured = writer.buf.lock().unwrap()[start_offset..].to_vec();
    let output = String::from_utf8(captured).unwrap();
    assert!(
        output.contains("log-check-01"),
        "expected request_id in logs: {output}"
    );
    assert!(
        output.contains("/health/live"),
        "expected path in logs: {output}"
    );
    assert!(!output.contains("secret_token"));
    assert!(!output.contains("top_secret_987"));
    assert!(!output.contains("otp"));
    assert!(!output.contains("654321"));
}

#[tokio::test]
async fn not_found_and_method_not_allowed_return_standard_json_error() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app(AppState::from_config(db, config).unwrap());

    // 405 on existing route with unsupported method
    let res_405 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, req_id, err) = read_json_error(res_405).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "METHOD_NOT_ALLOWED");

    // 404 on root and nested /api/v1
    for path in ["/missing", "/api/v1/missing"] {
        let res_404 = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (status, req_id, err) = read_json_error(res_404).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(req_id.is_some());
        assert_eq!(err.error.code, "NOT_FOUND");
    }
}

#[tokio::test]
async fn body_limit_413_returns_standard_json_error() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    let oversized = format!(r#"{{"count":1,"name":"{}"}}"#, "x".repeat(128));
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=1")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::CONTENT_LENGTH, oversized.len().to_string())
                .body(Body::from(oversized))
                .unwrap(),
        )
        .await
        .unwrap();

    let (status, req_id, err) = read_json_error(res).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "PAYLOAD_TOO_LARGE");
}

#[tokio::test]
async fn streaming_body_without_content_length_exceeding_limit_returns_413_json() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let oversized = format!(r#"{{"count":1,"name":"{}"}}"#, "x".repeat(128));
    let chunk_hex = format!("{:x}", oversized.len());
    let raw_request = format!(
        "POST /test/input?page=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{chunk_hex}\r\n{oversized}\r\n0\r\n\r\n"
    );

    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(raw_request.as_bytes()).await.unwrap();
    let mut raw_response = Vec::new();
    stream.read_to_end(&mut raw_response).await.unwrap();
    server.abort();

    let response_text = String::from_utf8_lossy(&raw_response);
    assert!(
        response_text.starts_with("HTTP/1.1 413"),
        "expected 413 status line, got:\n{response_text}"
    );
    let (_, body_text) = response_text
        .split_once("\r\n\r\n")
        .expect("HTTP response has headers and body");
    let parsed: ErrorEnvelope = serde_json::from_str(body_text).expect("valid JSON error body");
    assert_eq!(parsed.error.code, "PAYLOAD_TOO_LARGE");
    assert!(parsed.error.fields.is_none());
}

#[tokio::test]
async fn request_timeout_408_returns_standard_json_error() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    let res = app
        .oneshot(
            Request::builder()
                .uri("/test/slow")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let (status, req_id, err) = read_json_error(res).await;
    assert_eq!(status, StatusCode::REQUEST_TIMEOUT);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "REQUEST_TIMEOUT");
}

#[tokio::test]
async fn caught_panic_500_returns_standard_json_error_without_leaking_details() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    let res = app
        .oneshot(
            Request::builder()
                .uri("/test/panic")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let (status, req_id, err) = read_json_error(res).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "INTERNAL_ERROR");
    assert_eq!(err.error.message, "An unexpected error occurred.");
    assert!(!err.error.message.contains("sensitive internal panic"));
}

#[tokio::test]
async fn bad_input_and_validation_errors_return_standard_json_error() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    // 1. Missing Content-Type
    let res_ct = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=1")
                .body(Body::from(r#"{"count":1,"name":"a"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_ct).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.error.code, "BAD_REQUEST");

    // 2. Malformed JSON syntax
    let res_syntax = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{bad"))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_syntax).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.error.code, "BAD_REQUEST");

    // 3. Schema / type mismatch
    let res_data = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"count":"oops","name":"a"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_data).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.error.code, "BAD_REQUEST");

    // 4. Invalid query parameter
    let res_query = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=not_a_num")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"count":1,"name":"a"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_query).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.error.code, "BAD_REQUEST");
    assert!(!err.error.message.contains("not_a_num"));

    // 5. Validation error with fields map
    let res_validation = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/test/input?page=1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"count":1,"name":"   "}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_validation).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err.error.code, "VALIDATION_ERROR");
    let fields = err.error.fields.expect("validation fields must be present");
    assert!(fields.contains_key("name"));
}

#[tokio::test]
async fn non_json_4xx_responses_keep_status_and_headers_with_standard_json_body() {
    let config = test_config(unused_local_database_url());
    let db = create_lazy_pool(&config).unwrap();
    let app = build_app_with_extra_routes(
        AppState::from_config(db, config).unwrap(),
        Some(extra_test_routes()),
    );

    // 401 preserves status and WWW-Authenticate header
    let res_401 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/test/plain-401")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res_401.headers().get(header::WWW_AUTHENTICATE).unwrap(),
        "Bearer"
    );
    let (status, req_id, err) = read_json_error(res_401).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "UNAUTHORIZED");
    assert!(err.error.fields.is_none());

    // 403 preserves status
    let res_403 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/test/plain-403")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_403).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err.error.code, "FORBIDDEN");

    // 409 preserves status
    let res_409 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/test/plain-409")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, err) = read_json_error(res_409).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(err.error.code, "CONFLICT");

    // 429 preserves status and Retry-After header
    let res_429 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/test/plain-429")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_429.headers().get(header::RETRY_AFTER).unwrap(), "60");
    let (status, req_id, err) = read_json_error(res_429).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "TOO_MANY_REQUESTS");

    // Other non-JSON 4xx (415) preserves its original status and headers
    let res_415 = app
        .oneshot(
            Request::builder()
                .uri("/test/plain-415")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res_415.headers().get(header::ACCEPT).unwrap(),
        "application/json"
    );
    let (status, req_id, err) = read_json_error(res_415).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(req_id.is_some());
    assert_eq!(err.error.code, "BAD_REQUEST");
}
