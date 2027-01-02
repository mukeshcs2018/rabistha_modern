#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Json, Router,
    body::Body,
    extract::connect_info::MockConnectInfo,
    http::{Method, Request, StatusCode, header},
    routing::get,
};
use http_body_util::BodyExt;
use ipnet::IpNet;
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::OnceCell;
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, build_app_with_extra_routes, openapi_spec},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::{AppError, ErrorEnvelope},
    modules::auth::{
        dto::AuthResponse,
        email::{EmailMessage, EmailSender},
        extractors::AuthenticatedUser,
        password::PasswordService,
        service::create_or_promote_admin,
        totp::TotpService,
        turnstile::TurnstileVerifier,
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL auth tests");

    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&database_url)
        .await
        .expect("connect to PostgreSQL");

    MIGRATED_ONCE
        .get_or_init(|| async {
            run_migrations(&pool).await.expect("run migrations");
        })
        .await;

    pool
}

fn test_auth_config(database_url: String) -> Config {
    Config {
        app_env: AppEnv::Development,
        api_host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        api_port: 8080,
        database_url,
        db_max_connections: 8,
        db_acquire_timeout: Duration::from_secs(5),
        request_timeout: Duration::from_secs(15),
        body_limit_bytes: 1_048_576,
        log_format: LogFormat::Json,
        rust_log: "info,rabistha_backend=debug".to_owned(),
        otp_hmac_secret: b"rabistha_test_otp_hmac_secret_at_least_32_bytes".to_vec(),
        totp_encryption_key: [0x42_u8; 32],
        session_idle_duration: Duration::from_secs(60 * 60),
        session_absolute_duration: Duration::from_secs(30 * 86_400),
        cookie_secure: false,
        trusted_origins: vec!["http://127.0.0.1:3000".to_owned()],
        trust_proxy_ip: false,
        turnstile_mode: TurnstileMode::DevBypass,
        turnstile_secret_key: None,
        email_mode: EmailMode::DevLog,
        password_hash_concurrency: 2,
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

#[derive(Default)]
struct MemoryEmailSender {
    sent: Mutex<Vec<EmailMessage>>,
}

impl MemoryEmailSender {
    fn drain(&self) -> Vec<EmailMessage> {
        let mut guard = self.sent.lock().unwrap();
        std::mem::take(&mut *guard)
    }

    fn count(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

#[async_trait]
impl EmailSender for MemoryEmailSender {
    async fn send(&self, message: EmailMessage) -> Result<(), AppError> {
        self.sent.lock().unwrap().push(message);
        Ok(())
    }
}

struct StubTurnstileVerifier;

#[async_trait]
impl TurnstileVerifier for StubTurnstileVerifier {
    async fn verify(&self, token: &str, _client_ip: Option<IpAddr>) -> Result<(), AppError> {
        match token.trim() {
            "" => Err(AppError::bad_request(
                "Human verification token is required.",
            )),
            "reject-bot" => Err(AppError::forbidden("Human verification failed.")),
            _ => Ok(()),
        }
    }
}

fn build_test_app(pool: &PgPool, config: Config) -> (Router, Arc<MemoryEmailSender>, AppState) {
    ensure_rustls_provider();
    let email = Arc::new(MemoryEmailSender::default());
    let turnstile = Arc::new(StubTurnstileVerifier);
    let state = AppState::with_overrides(pool.clone(), config, turnstile, email.clone());
    let app = build_app(state.clone());
    (app, email, state)
}

fn extract_otp_from_email(msg: &EmailMessage) -> String {
    msg.text_body
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 6)
        .unwrap_or_else(|| panic!("expected 6-digit OTP in email body: {}", msg.text_body))
        .to_owned()
}

fn extract_cookie_pair(set_cookie_header: &str) -> (&str, &str) {
    let first_part = set_cookie_header.split(';').next().unwrap();
    first_part.split_once('=').unwrap()
}

fn unique_test_email(prefix: &str) -> String {
    format!("{prefix}-{}@rabistha.test", Uuid::new_v4())
}

fn unique_test_ipv6() -> IpAddr {
    let rand_bits = Uuid::new_v4().as_u128() & 0xffff_ffff_ffff_ffff_u128;
    IpAddr::V6(Ipv6Addr::from(
        0x2001_0db8_0000_0000_0000_0000_0000_0000_u128 | rand_bits,
    ))
}

async fn post_json(app: &Router, path: &str, payload: Value) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn parse_json_body(res: axum::response::Response) -> (StatusCode, header::HeaderMap, Value) {
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        panic!(
            "failed to parse JSON response ({status}): {err}; raw={}",
            String::from_utf8_lossy(&bytes)
        )
    });
    (status, headers, body)
}

async fn parse_error(
    res: axum::response::Response,
) -> (StatusCode, header::HeaderMap, ErrorEnvelope) {
    let (status, headers, raw) = parse_json_body(res).await;
    let err: ErrorEnvelope = serde_json::from_value(raw).unwrap();
    (status, headers, err)
}

async fn cleanup_user_and_otps(pool: &PgPool, email: &str) {
    let lower = email.to_ascii_lowercase();
    let _ = sqlx::query!("DELETE FROM users WHERE LOWER(email) = $1", lower)
        .execute(pool)
        .await;
    let _ = sqlx::query!("DELETE FROM otp_codes WHERE email = $1", lower)
        .execute(pool)
        .await;
}

#[tokio::test]
async fn openapi_spec_exports_expected_v1_paths_and_security_schemes() {
    let spec = openapi_spec();
    let json = serde_json::to_value(&spec).unwrap();
    let paths = json.get("paths").and_then(Value::as_object).unwrap();

    for expected_path in [
        "/api/v1/auth/otp/request",
        "/api/v1/auth/signup",
        "/api/v1/auth/login",
        "/api/v1/auth/otp/login",
        "/api/v1/auth/password-reset/confirm",
        "/api/v1/auth/logout",
        "/api/v1/me",
    ] {
        assert!(
            paths.contains_key(expected_path),
            "OpenAPI spec missing path {expected_path}"
        );
    }

    let schemes = json
        .pointer("/components/securitySchemes")
        .and_then(Value::as_object)
        .unwrap();
    assert!(schemes.contains_key("cookieAuth"));
    assert!(schemes.contains_key("bearerAuth"));
}

#[tokio::test]
async fn otp_signup_password_login_cookie_csrf_and_logout_flow() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let (app, email_sender, _state) = build_test_app(pool, test_auth_config(database_url));

    let mixed_email = format!("Asha.Sharma+{}@Example.COM", Uuid::new_v4());
    let lower_email = mixed_email.to_ascii_lowercase();
    let password = "StrongLinenPassword#2027";

    // Turnstile failure is rejected with 403
    let bot_res = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": mixed_email,
            "purpose": "signup",
            "turnstile_token": "reject-bot"
        }),
    )
    .await;
    let (status, _, err) = parse_error(bot_res).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err.error.code, "FORBIDDEN");

    // 1. Request signup OTP
    let otp_res = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": mixed_email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let (status, headers, _) = parse_json_body(otp_res).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store, private"
    );

    let sent = email_sender.drain();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, lower_email);
    let otp_code = extract_otp_from_email(&sent[0]);

    // DB must not contain plaintext OTP code
    let stored_hash: Vec<u8> = sqlx::query_scalar!(
        "SELECT code_hash FROM otp_codes WHERE email = $1 AND purpose = 'signup' LIMIT 1",
        lower_email
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored_hash.len(), 32);
    assert_ne!(stored_hash, otp_code.as_bytes());

    // 2. Complete signup as web client
    let signup_res = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": mixed_email,
            "password": password,
            "full_name": "Asha Sharma",
            "otp_code": otp_code,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    let (status, headers, body) = parse_json_body(signup_res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store, private"
    );

    let set_cookie = headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/"));
    let (cookie_name, raw_cookie_token) = extract_cookie_pair(&set_cookie);
    assert_eq!(cookie_name, "rabistha_session");

    let auth: AuthResponse = serde_json::from_value(body).unwrap();
    assert_eq!(auth.user.email, lower_email);
    assert!(auth.user.email_verified);
    assert_eq!(auth.user.roles, vec!["customer"]);
    assert!(auth.user.permissions.contains(&"profile:read".to_owned()));
    assert!(auth.session_token.is_none());

    // Single-use OTP must now have consumed_at set
    let consumed_count: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*)::BIGINT FROM otp_codes WHERE email = $1 AND consumed_at IS NOT NULL",
        lower_email
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(consumed_count, 1);

    // 3. GET /api/v1/me succeeds with session cookie
    let me_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::COOKIE, format!("{cookie_name}={raw_cookie_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, me_body) = parse_json_body(me_res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store, private"
    );
    assert_eq!(me_body.pointer("/user/email").unwrap(), &json!(lower_email));

    // 4. Unsafe cookie request WITHOUT Origin or WITH untrusted Origin must be rejected (403)
    for maybe_origin in [None, Some("https://evil.example")] {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/logout")
            .header(header::COOKIE, format!("{cookie_name}={raw_cookie_token}"));
        if let Some(origin) = maybe_origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        let csrf_res = app
            .clone()
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (status, _, err) = parse_error(csrf_res).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(err.error.code, "FORBIDDEN");
    }

    // 5. Logout WITH trusted Origin revokes session & clears cookie
    let logout_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(header::COOKIE, format!("{cookie_name}={raw_cookie_token}"))
                .header(header::ORIGIN, "http://127.0.0.1:3000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, _) = parse_json_body(logout_res).await;
    assert_eq!(status, StatusCode::OK);
    let clear_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(clear_cookie.contains("Max-Age=0"));

    // Subsequent /me with revoked token returns 401
    let me_after_logout = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::COOKIE, format!("{cookie_name}={raw_cookie_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_after_logout.status(), StatusCode::UNAUTHORIZED);

    // 6. Password login issues a brand-new session token
    let login_res = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": mixed_email,
            "password": password,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    let (status, headers, _) = parse_json_body(login_res).await;
    assert_eq!(status, StatusCode::OK);
    let login_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    let (_, new_raw_token) = extract_cookie_pair(login_cookie);
    assert_ne!(new_raw_token, raw_cookie_token);

    cleanup_user_and_otps(pool, &lower_email).await;
}

#[tokio::test]
async fn otp_cooldown_five_attempts_expiry_and_daily_caps() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let (app, email_sender, state) = build_test_app(pool, test_auth_config(database_url));

    let email = unique_test_email("otp-limits");
    let test_ip = unique_test_ipv6();
    let app_with_ip = app
        .clone()
        .layer(MockConnectInfo(SocketAddr::new(test_ip, 44321)));

    // First OTP request succeeds
    let first = post_json(
        &app_with_ip,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(first.status(), StatusCode::ACCEPTED);
    let real_otp = extract_otp_from_email(&email_sender.drain()[0]);

    // Resend within 60s returns 429 with Retry-After
    let second = post_json(
        &app_with_ip,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let (status, headers, err) = parse_error(second).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(err.error.code, "TOO_MANY_REQUESTS");
    let retry_after: u64 = headers
        .get(header::RETRY_AFTER)
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry_after));

    // 5 failed OTP attempts lock out even the real code on the 6th try
    for attempt in 1..=5 {
        let bad_try = post_json(
            &app,
            "/api/v1/auth/signup",
            json!({
                "email": email,
                "password": "StrongLinenPassword#2027",
                "full_name": "Attempt Tester",
                "otp_code": "000000",
                "turnstile_token": "valid-token",
                "client_type": "web"
            }),
        )
        .await;
        assert_eq!(
            bad_try.status(),
            StatusCode::UNAUTHORIZED,
            "attempt {attempt} failed check"
        );
    }

    let attempts: i16 = sqlx::query_scalar!(
        "SELECT attempts FROM otp_codes WHERE email = $1 AND purpose = 'signup' ORDER BY created_at DESC LIMIT 1",
        email
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(attempts, 5);

    let locked_out = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": email,
            "password": "StrongLinenPassword#2027",
            "full_name": "Attempt Tester",
            "otp_code": real_otp,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    assert_eq!(locked_out.status(), StatusCode::UNAUTHORIZED);

    // Expired OTP fails even with valid code
    let fresh_email = unique_test_email("otp-expired");
    let res = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": fresh_email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    let fresh_otp = extract_otp_from_email(&email_sender.drain()[0]);

    sqlx::query!(
        "UPDATE otp_codes SET expires_at = created_at + interval '1 second', created_at = now() - interval '15 minutes' WHERE email = $1",
        fresh_email
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE otp_codes SET expires_at = now() - interval '5 minutes' WHERE email = $1",
        fresh_email
    )
    .execute(pool)
    .await
    .unwrap();

    let expired_res = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": fresh_email,
            "password": "StrongLinenPassword#2027",
            "full_name": "Expired OTP",
            "otp_code": fresh_otp,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    assert_eq!(expired_res.status(), StatusCode::UNAUTHORIZED);

    // Daily cap per email (10)
    let cap_email = unique_test_email("daily-email-cap");
    let dummy_hash = state.otp.hash_code(&cap_email, "signup", "123456").unwrap();
    for i in 0..10 {
        sqlx::query!(
            r#"
            INSERT INTO otp_codes (email, purpose, code_hash, expires_at, created_at)
            VALUES ($1, 'signup', $2, now() - interval '1 minute', now() - make_interval(mins => $3))
            "#,
            cap_email,
            &dummy_hash[..],
            120 + i
        )
        .execute(pool)
        .await
        .unwrap();
    }
    let email_capped = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": cap_email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(email_capped.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(email_capped.headers().contains_key(header::RETRY_AFTER));

    // Daily cap per IP (25) blocks another request even with brand-new email
    let ip_cap_addr = unique_test_ipv6();
    let ip_cap_net = IpNet::from(ip_cap_addr);
    for i in 0..25 {
        let synthetic_email = format!("ipcap-{i}-{}@rabistha.test", Uuid::new_v4());
        sqlx::query!(
            r#"
            INSERT INTO otp_codes (email, purpose, code_hash, request_ip, expires_at, created_at)
            VALUES ($1, 'signup', $2, $3, now() - interval '1 minute', now() - make_interval(mins => $4))
            "#,
            synthetic_email,
            &dummy_hash[..],
            ip_cap_net,
            120 + i
        )
        .execute(pool)
        .await
        .unwrap();
    }
    let app_ip_capped = app.layer(MockConnectInfo(SocketAddr::new(ip_cap_addr, 55000)));
    let ip_capped_email = unique_test_email("fresh-after-ip-cap");
    let ip_capped_res = post_json(
        &app_ip_capped,
        "/api/v1/auth/otp/request",
        json!({
            "email": ip_capped_email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(ip_capped_res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(ip_capped_res.headers().contains_key(header::RETRY_AFTER));

    let _ = sqlx::query!("DELETE FROM otp_codes WHERE request_ip = $1", ip_cap_net)
        .execute(pool)
        .await;
    let _ = sqlx::query!(
        "DELETE FROM otp_codes WHERE request_ip = $1",
        IpNet::from(test_ip)
    )
    .execute(pool)
    .await;
    cleanup_user_and_otps(pool, &email).await;
    cleanup_user_and_otps(pool, &fresh_email).await;
    cleanup_user_and_otps(pool, &cap_email).await;
}

#[tokio::test]
async fn generic_responses_and_password_reset_revokes_all_sessions() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let (app, email_sender, _) = build_test_app(pool, test_auth_config(database_url));

    // Nonexistent user OTP login/reset must return generic 202 without sending email
    let ghost_email = unique_test_email("ghost");
    for purpose in ["login", "password_reset"] {
        let res = post_json(
            &app,
            "/api/v1/auth/otp/request",
            json!({
                "email": format!("{purpose}-{ghost_email}"),
                "purpose": purpose,
                "turnstile_token": "valid-token"
            }),
        )
        .await;
        let (status, _, body) = parse_json_body(res).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(
            body.get("message").unwrap(),
            "If the email is eligible, a verification code has been sent."
        );
    }
    assert_eq!(email_sender.count(), 0);

    // Unknown user login returns exact same generic 401
    let ghost_login = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": ghost_email,
            "password": "AnyPassword123!",
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    let (status, _, ghost_err) = parse_error(ghost_login).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(ghost_err.error.message, "Invalid credentials.");

    // Sign up real user
    let email = unique_test_email("reset-flow");
    post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let signup_code = extract_otp_from_email(&email_sender.drain()[0]);
    let signup_res = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": email,
            "password": "OldPassword#2027",
            "full_name": "Meera Kapoor",
            "otp_code": signup_code,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    let (_, headers, _) = parse_json_body(signup_res).await;
    let (cookie_name, old_cookie) =
        extract_cookie_pair(headers.get(header::SET_COOKIE).unwrap().to_str().unwrap());

    // Wrong password yields identical generic 401 message as nonexistent user
    let bad_pw = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": email,
            "password": "WrongPassword#2027",
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    let (status, _, bad_pw_err) = parse_error(bad_pw).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(bad_pw_err.error.message, ghost_err.error.message);

    // Request password reset OTP and confirm
    let reset_req = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "password_reset",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(reset_req.status(), StatusCode::ACCEPTED);
    let reset_code = extract_otp_from_email(&email_sender.drain()[0]);

    let reset_confirm = post_json(
        &app,
        "/api/v1/auth/password-reset/confirm",
        json!({
            "email": email,
            "otp_code": reset_code,
            "new_password": "NewStrongPassword#2027",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(reset_confirm.status(), StatusCode::OK);

    // Old session cookie must now be revoked
    let me_old = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::COOKIE, format!("{cookie_name}={old_cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_old.status(), StatusCode::UNAUTHORIZED);

    // Old password rejected, new password accepted
    let old_pw_login = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": email,
            "password": "OldPassword#2027",
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    assert_eq!(old_pw_login.status(), StatusCode::UNAUTHORIZED);

    let new_pw_login = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": email,
            "password": "NewStrongPassword#2027",
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    assert_eq!(new_pw_login.status(), StatusCode::OK);

    cleanup_user_and_otps(pool, &email).await;
    for purpose in ["login", "password_reset"] {
        cleanup_user_and_otps(pool, &format!("{purpose}-{ghost_email}")).await;
    }
}

#[tokio::test]
async fn mobile_bearer_channel_separation_session_expiry_and_blocking() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let (app, email_sender, _) = build_test_app(pool, test_auth_config(database_url));

    let email = unique_test_email("mobile-channel");
    post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let code = extract_otp_from_email(&email_sender.drain()[0]);

    // Mobile signup returns Bearer token and no Set-Cookie
    let signup_res = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": email,
            "password": "MobilePassword#2027",
            "full_name": "Kavya Nair",
            "otp_code": code,
            "turnstile_token": "valid-token",
            "client_type": "mobile"
        }),
    )
    .await;
    let (status, headers, body) = parse_json_body(signup_res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(headers.get(header::SET_COOKIE).is_none());

    let auth: AuthResponse = serde_json::from_value(body).unwrap();
    let bearer_token = auth.session_token.expect("mobile receives bearer token");

    // Bearer token works on /api/v1/me
    let me_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::AUTHORIZATION, format!("Bearer {bearer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_ok.status(), StatusCode::OK);

    // Channel separation: mobile token sent as web Cookie is rejected
    let wrong_channel = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::COOKIE, format!("rabistha_session={bearer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_channel.status(), StatusCode::UNAUTHORIZED);

    // Idle expiry rejects and deletes session
    sqlx::query!(
        "UPDATE sessions SET created_at = now() - interval '10 seconds', idle_expires_at = now() - interval '1 second' WHERE user_id = $1",
        auth.user.id
    )
    .execute(pool)
    .await
    .unwrap();
    let idle_expired = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::AUTHORIZATION, format!("Bearer {bearer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(idle_expired.status(), StatusCode::UNAUTHORIZED);

    // Absolute expiry also rejects and deletes session
    let abs_login_req = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": email,
            "password": "MobilePassword#2027",
            "turnstile_token": "valid-token",
            "client_type": "mobile"
        }),
    )
    .await;
    let (_, _, abs_body) = parse_json_body(abs_login_req).await;
    let abs_auth: AuthResponse = serde_json::from_value(abs_body).unwrap();
    let abs_token = abs_auth.session_token.unwrap();
    sqlx::query!(
        "UPDATE sessions SET created_at = now() - interval '35 days', idle_expires_at = now() - interval '10 seconds', expires_at = now() - interval '1 second' WHERE user_id = $1",
        auth.user.id
    )
    .execute(pool)
    .await
    .unwrap();
    let abs_expired = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::AUTHORIZATION, format!("Bearer {abs_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(abs_expired.status(), StatusCode::UNAUTHORIZED);

    // Passwordless OTP login works for verified non-admin customer
    sqlx::query!(
        "UPDATE otp_codes SET created_at = now() - interval '5 minutes' WHERE email = $1",
        email
    )
    .execute(pool)
    .await
    .unwrap();
    post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": email,
            "purpose": "login",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let otp_login_code = extract_otp_from_email(&email_sender.drain()[0]);
    let otp_login_res = post_json(
        &app,
        "/api/v1/auth/otp/login",
        json!({
            "email": email,
            "otp_code": otp_login_code,
            "turnstile_token": "valid-token",
            "client_type": "mobile"
        }),
    )
    .await;
    let (status, _, otp_body) = parse_json_body(otp_login_res).await;
    assert_eq!(status, StatusCode::OK);
    let otp_auth: AuthResponse = serde_json::from_value(otp_body).unwrap();
    let second_token = otp_auth.session_token.unwrap();

    // Blocking user revokes sessions and rejects /me with 403
    sqlx::query!(
        "UPDATE users SET blocked_at = now(), blocked_reason = 'chargeback' WHERE id = $1",
        auth.user.id
    )
    .execute(pool)
    .await
    .unwrap();
    let blocked_me = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/me")
                .header(header::AUTHORIZATION, format!("Bearer {second_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked_me.status(), StatusCode::FORBIDDEN);

    let remaining_sessions: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*)::BIGINT FROM sessions WHERE user_id = $1",
        auth.user.id
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(remaining_sessions, 0);

    cleanup_user_and_otps(pool, &email).await;
}

async fn admin_only_test_handler(auth: AuthenticatedUser) -> Result<Json<Value>, AppError> {
    auth.require_permission("users:block")?;
    Ok(Json(json!({ "ok": true })))
}

#[tokio::test]
async fn admin_cli_totp_requirement_otp_login_block_and_rbac_permission_guard() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let mut cfg = test_auth_config(database_url.clone());
    cfg.cookie_secure = true;
    cfg.trust_proxy_ip = true;

    ensure_rustls_provider();
    let email_sender = Arc::new(MemoryEmailSender::default());
    let state = AppState::with_overrides(
        pool.clone(),
        cfg,
        Arc::new(StubTurnstileVerifier),
        email_sender.clone(),
    );
    let extra = Router::new().route("/api/v1/admin/ping", get(admin_only_test_handler));
    let app = build_app_with_extra_routes(state, Some(extra));

    // Create customer for RBAC negative test
    let customer_email = unique_test_email("customer-rbac");
    post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": customer_email,
            "purpose": "signup",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    let cust_code = extract_otp_from_email(&email_sender.drain()[0]);
    let cust_res = post_json(
        &app,
        "/api/v1/auth/signup",
        json!({
            "email": customer_email,
            "password": "CustomerPassword#2027",
            "full_name": "Customer User",
            "otp_code": cust_code,
            "turnstile_token": "valid-token",
            "client_type": "mobile"
        }),
    )
    .await;
    let cust_auth: AuthResponse =
        serde_json::from_value(parse_json_body(cust_res).await.2).unwrap();
    let customer_token = cust_auth.session_token.unwrap();

    // Provision admin via CLI domain service
    let admin_email = unique_test_email("founder-admin");
    let admin_pw = "FounderAdminPassphrase#2027";
    let passwords = PasswordService::new(1);
    let totp_svc = TotpService::new([0x42_u8; 32]);
    let created_admin = create_or_promote_admin(
        pool,
        &passwords,
        &totp_svc,
        &admin_email,
        "Rabistha Founder",
        admin_pw.to_owned(),
    )
    .await
    .unwrap();

    let audit_count: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*)::BIGINT FROM audit_log WHERE actor_user_id = $1 AND action = 'admin.created'",
        created_admin.user_id
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(audit_count, 1);

    // Admin login without TOTP or wrong TOTP must fail (401)
    let missing_totp = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": admin_email,
            "password": admin_pw,
            "turnstile_token": "valid-token",
            "client_type": "web"
        }),
    )
    .await;
    assert_eq!(missing_totp.status(), StatusCode::UNAUTHORIZED);

    let wrong_totp = post_json(
        &app,
        "/api/v1/auth/login",
        json!({
            "email": admin_email,
            "password": admin_pw,
            "turnstile_token": "valid-token",
            "client_type": "web",
            "totp_code": "000000"
        }),
    )
    .await;
    assert_eq!(wrong_totp.status(), StatusCode::UNAUTHORIZED);

    // Admin passwordless OTP login must not deliver email and must fail
    let admin_otp_req = post_json(
        &app,
        "/api/v1/auth/otp/request",
        json!({
            "email": admin_email,
            "purpose": "login",
            "turnstile_token": "valid-token"
        }),
    )
    .await;
    assert_eq!(admin_otp_req.status(), StatusCode::ACCEPTED);
    assert_eq!(email_sender.count(), 0);

    // Admin login with valid TOTP succeeds and uses __Host- cookie when cookie_secure = true
    let totp = Totp::from_url(&created_admin.otpauth_url).unwrap();
    let valid_totp = totp.generate_current().to_string();
    let app_loopback = app.clone().layer(MockConnectInfo(SocketAddr::V4(
        std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, 12345),
    )));
    let admin_login = app_loopback
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("cf-connecting-ip", "198.51.100.42")
                .body(Body::from(
                    json!({
                        "email": admin_email,
                        "password": admin_pw,
                        "turnstile_token": "valid-token",
                        "client_type": "web",
                        "totp_code": valid_totp
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = parse_json_body(admin_login).await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("Secure"));
    let (cookie_name, admin_cookie) = extract_cookie_pair(set_cookie);
    assert_eq!(cookie_name, "__Host-rabistha_session");

    let admin_auth: AuthResponse = serde_json::from_value(body).unwrap();
    assert!(admin_auth.user.roles.contains(&"admin".to_owned()));
    assert!(
        admin_auth
            .user
            .permissions
            .contains(&"users:block".to_owned())
    );

    // Verify CF-Connecting-IP was persisted for the session when coming from loopback proxy
    let session_ip: Option<IpNet> = sqlx::query_scalar!(
        "SELECT ip_address FROM sessions WHERE user_id = $1 LIMIT 1",
        created_admin.user_id
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        session_ip,
        Some(IpNet::from(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 42))))
    );

    // RBAC guard: customer denied (403), admin allowed (200)
    let cust_admin_ping = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/admin/ping")
                .header(header::AUTHORIZATION, format!("Bearer {customer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cust_admin_ping.status(), StatusCode::FORBIDDEN);

    let admin_ping = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/admin/ping")
                .header(header::COOKIE, format!("{cookie_name}={admin_cookie}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(admin_ping.status(), StatusCode::OK);

    let _ = sqlx::query!(
        "DELETE FROM audit_log WHERE actor_user_id = $1",
        created_admin.user_id
    )
    .execute(pool)
    .await;
    cleanup_user_and_otps(pool, &customer_email).await;
    cleanup_user_and_otps(pool, &admin_email).await;
}
