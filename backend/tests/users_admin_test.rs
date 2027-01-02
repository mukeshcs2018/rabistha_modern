#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::OnceCell;
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, openapi_spec},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::{AppError, ErrorEnvelope},
    modules::{
        admin::dto::{AdminUserDetailResponse, AdminUsersListResponse, AuditLogsListResponse},
        auth::{
            dto::AuthResponse,
            email::{EmailMessage, EmailSender},
            password::PasswordService,
            service::create_or_promote_admin,
            totp::TotpService,
            turnstile::TurnstileVerifier,
        },
        users::dto::{AddressResponse, AddressesListResponse},
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL users/admin tests");

    let pool = PgPoolOptions::new()
        .max_connections(5)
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

fn test_config(database_url: String) -> Config {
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
        session_idle_duration: Duration::from_secs(3600),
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
        std::mem::take(&mut *self.sent.lock().unwrap())
    }
}

#[async_trait]
impl EmailSender for MemoryEmailSender {
    async fn send(&self, message: EmailMessage) -> Result<(), AppError> {
        self.sent.lock().unwrap().push(message);
        Ok(())
    }
}

struct AcceptAllTurnstile;

#[async_trait]
impl TurnstileVerifier for AcceptAllTurnstile {
    async fn verify(&self, _token: &str, _client_ip: Option<IpAddr>) -> Result<(), AppError> {
        Ok(())
    }
}

fn build_test_app(pool: &PgPool, config: Config) -> (Router, Arc<MemoryEmailSender>) {
    ensure_rustls_provider();
    let email = Arc::new(MemoryEmailSender::default());
    let state = AppState::with_overrides(
        pool.clone(),
        config,
        Arc::new(AcceptAllTurnstile),
        email.clone(),
    );
    (build_app(state), email)
}

fn extract_otp(msg: &EmailMessage) -> String {
    msg.text_body
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| s.len() == 6)
        .unwrap()
        .to_owned()
}

async fn json_request(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(payload) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };

    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    (status, parsed)
}

async fn signup_mobile_customer(
    app: &Router,
    emails: &MemoryEmailSender,
    prefix: &str,
) -> (Uuid, String, String) {
    let email = format!("{prefix}-{}@rabistha.test", Uuid::new_v4());
    let (status, _) = json_request(
        app,
        Method::POST,
        "/api/v1/auth/otp/request",
        None,
        Some(json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "ok"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = extract_otp(&emails.drain()[0]);

    let (status, body) = json_request(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "email": email,
            "password": "CustomerPassword#2027",
            "full_name": "Initial Name",
            "otp_code": code,
            "turnstile_token": "ok",
            "client_type": "mobile"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let auth: AuthResponse = serde_json::from_value(body).unwrap();
    (auth.user.id, email, auth.session_token.unwrap())
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid, email: &str) {
    let _ = sqlx::query!("DELETE FROM audit_log WHERE actor_user_id = $1", user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query!("DELETE FROM users WHERE id = $1", user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query!(
        "DELETE FROM otp_codes WHERE email = $1",
        email.to_ascii_lowercase()
    )
    .execute(pool)
    .await;
}

#[tokio::test]
async fn openapi_spec_exposes_users_addresses_and_admin_paths() {
    let json = serde_json::to_value(openapi_spec()).unwrap();
    let paths = json.get("paths").and_then(Value::as_object).unwrap();
    for expected in [
        "/api/v1/auth/sessions/revoke-all",
        "/api/v1/me",
        "/api/v1/addresses",
        "/api/v1/addresses/{id}",
        "/api/v1/admin/users",
        "/api/v1/admin/users/{id}",
        "/api/v1/admin/users/{id}/block",
        "/api/v1/admin/users/{id}/unblock",
        "/api/v1/admin/users/{id}/roles",
        "/api/v1/admin/audit-logs",
    ] {
        assert!(paths.contains_key(expected), "missing {expected}");
    }
}

#[tokio::test]
async fn profile_addresses_crud_default_toggle_validation_and_idor_protection() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let db_url = std::env::var("DATABASE_URL").unwrap();
    let (app, emails) = build_test_app(pool, test_config(db_url));

    let (user_a_id, email_a, tok_a) = signup_mobile_customer(&app, &emails, "addr-a").await;
    let (user_b_id, email_b, tok_b) = signup_mobile_customer(&app, &emails, "addr-b").await;

    // 1. Update profile full_name
    let (status, body) = json_request(
        &app,
        Method::PATCH,
        "/api/v1/me",
        Some(&tok_a),
        Some(json!({ "full_name": "  Ananya Rao  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.pointer("/user/full_name").unwrap(), "Ananya Rao");

    // 2. Reject invalid Indian pincode and phone with 422 field errors
    let (status, body) = json_request(
        &app,
        Method::POST,
        "/api/v1/addresses",
        Some(&tok_a),
        Some(json!({
            "recipient_name": "Ananya Rao",
            "phone": "123",
            "line1": "12 MG Road",
            "city": "Bengaluru",
            "state": "Karnataka",
            "pincode": "010001"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let err: ErrorEnvelope = serde_json::from_value(body).unwrap();
    let fields = err.error.fields.unwrap();
    assert!(fields.contains_key("pincode"));
    assert!(fields.contains_key("phone"));

    // 3. First address defaults automatically
    let (status, body) = json_request(
        &app,
        Method::POST,
        "/api/v1/addresses",
        Some(&tok_a),
        Some(json!({
            "label": "Home",
            "recipient_name": "Ananya Rao",
            "phone": "+91 9876543210",
            "line1": "12 MG Road",
            "line2": "Near Park",
            "city": "Bengaluru",
            "state": "Karnataka",
            "pincode": "560001"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let addr1: AddressResponse = serde_json::from_value(body).unwrap();
    assert!(addr1.address.is_default);
    assert_eq!(addr1.address.country, "IN");

    // 4. Second address with is_default=true demotes first address atomically
    let (status, body) = json_request(
        &app,
        Method::POST,
        "/api/v1/addresses",
        Some(&tok_a),
        Some(json!({
            "label": "Studio",
            "recipient_name": "Ananya Rao",
            "phone": "9876543210",
            "line1": "44 Indiranagar",
            "city": "Bengaluru",
            "state": "Karnataka",
            "pincode": "560038",
            "is_default": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let addr2: AddressResponse = serde_json::from_value(body).unwrap();
    assert!(addr2.address.is_default);

    let (status, body) =
        json_request(&app, Method::GET, "/api/v1/addresses", Some(&tok_a), None).await;
    assert_eq!(status, StatusCode::OK);
    let list: AddressesListResponse = serde_json::from_value(body).unwrap();
    assert_eq!(list.addresses.len(), 2);
    assert_eq!(
        list.addresses.iter().filter(|a| a.is_default).count(),
        1,
        "exactly one default address must exist"
    );

    // 5. IDOR protection: User B cannot update or delete User A's address
    let (status, _) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/addresses/{}", addr1.address.id),
        Some(&tok_b),
        Some(json!({ "city": "Mumbai" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = json_request(
        &app,
        Method::DELETE,
        &format!("/api/v1/addresses/{}", addr1.address.id),
        Some(&tok_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 6. Patch clearing line2 with empty string persists NULL
    let (status, body) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/addresses/{}", addr1.address.id),
        Some(&tok_a),
        Some(json!({ "line2": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let updated: AddressResponse = serde_json::from_value(body).unwrap();
    assert!(updated.address.line2.is_none());

    // 7. Deleting default address promotes remaining address to default
    let (status, _) = json_request(
        &app,
        Method::DELETE,
        &format!("/api/v1/addresses/{}", addr2.address.id),
        Some(&tok_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) =
        json_request(&app, Method::GET, "/api/v1/addresses", Some(&tok_a), None).await;
    assert_eq!(status, StatusCode::OK);
    let after_del: AddressesListResponse = serde_json::from_value(body).unwrap();
    assert_eq!(after_del.addresses.len(), 1);
    assert!(after_del.addresses[0].is_default);

    // 8. Revoke all other sessions keeps current, include_current revokes current
    let (_, second_login) = json_request(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email": email_a,
            "password": "CustomerPassword#2027",
            "turnstile_token": "ok",
            "client_type": "mobile"
        })),
    )
    .await;
    let tok_a_2: AuthResponse = serde_json::from_value(second_login).unwrap();
    let tok_a_2 = tok_a_2.session_token.unwrap();

    let (status, body) = json_request(
        &app,
        Method::POST,
        "/api/v1/auth/sessions/revoke-all",
        Some(&tok_a),
        Some(json!({ "include_current": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.get("revoked_count").unwrap(), 1);

    // Current session still works; second session was revoked
    let (s_cur, _) = json_request(&app, Method::GET, "/api/v1/me", Some(&tok_a), None).await;
    assert_eq!(s_cur, StatusCode::OK);
    let (s_other, _) = json_request(&app, Method::GET, "/api/v1/me", Some(&tok_a_2), None).await;
    assert_eq!(s_other, StatusCode::UNAUTHORIZED);

    let (status, _) = json_request(
        &app,
        Method::POST,
        "/api/v1/auth/sessions/revoke-all",
        Some(&tok_a),
        Some(json!({ "include_current": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (s_after, _) = json_request(&app, Method::GET, "/api/v1/me", Some(&tok_a), None).await;
    assert_eq!(s_after, StatusCode::UNAUTHORIZED);

    cleanup_user(pool, user_a_id, &email_a).await;
    cleanup_user(pool, user_b_id, &email_b).await;
}

#[tokio::test]
async fn admin_users_rbac_block_roles_and_cursor_pagination() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let db_url = std::env::var("DATABASE_URL").unwrap();
    let (app, emails) = build_test_app(pool, test_config(db_url));

    // Provision admin
    let admin_email = format!("admin-2c-{}@rabistha.test", Uuid::new_v4());
    let admin_pw = "AdminPassphrase#2027";
    let created_admin = create_or_promote_admin(
        pool,
        &PasswordService::new(1),
        &TotpService::new([0x42_u8; 32]),
        &admin_email,
        "Root Admin",
        admin_pw.to_owned(),
    )
    .await
    .unwrap();
    let totp = Totp::from_url(&created_admin.otpauth_url).unwrap();
    let (status, admin_login_body) = json_request(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email": admin_email,
            "password": admin_pw,
            "totp_code": totp.generate_current().to_string(),
            "turnstile_token": "ok",
            "client_type": "mobile"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let admin_tok = serde_json::from_value::<AuthResponse>(admin_login_body)
        .unwrap()
        .session_token
        .unwrap();

    // Create two users: customer + one promoted to staff
    let (cust_id, cust_email, cust_tok) = signup_mobile_customer(&app, &emails, "cust-2c").await;
    let (staff_id, staff_email, staff_tok) =
        signup_mobile_customer(&app, &emails, "staff-2c").await;

    // Customer denied /admin/*
    let (status, _) = json_request(
        &app,
        Method::GET,
        "/api/v1/admin/users",
        Some(&cust_tok),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Promote staff user via admin roles endpoint
    let (status, role_body) = json_request(
        &app,
        Method::PUT,
        &format!("/api/v1/admin/users/{staff_id}/roles"),
        Some(&admin_tok),
        Some(json!({ "roles": ["staff"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: AdminUserDetailResponse = serde_json::from_value(role_body).unwrap();
    assert_eq!(detail.user.roles, vec!["staff"]);

    // Staff lacks users:read, users:block, roles:manage, audit_log:read
    for (method, path, payload) in [
        (Method::GET, "/api/v1/admin/users".to_owned(), None),
        (Method::GET, "/api/v1/admin/audit-logs".to_owned(), None),
        (
            Method::POST,
            format!("/api/v1/admin/users/{cust_id}/block"),
            Some(json!({ "reason": "Unauthorized try" })),
        ),
        (
            Method::PUT,
            format!("/api/v1/admin/users/{cust_id}/roles"),
            Some(json!({ "roles": ["staff"] })),
        ),
    ] {
        let (st, _) = json_request(&app, method, &path, Some(&staff_tok), payload).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "staff should be denied {path}");
    }

    // Admin safety guards: self-block, promoting non-TOTP user to admin, removing own admin role
    let (st, _) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/users/{}/block", created_admin.user_id),
        Some(&admin_tok),
        Some(json!({ "reason": "Self block test" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = json_request(
        &app,
        Method::PUT,
        &format!("/api/v1/admin/users/{staff_id}/roles"),
        Some(&admin_tok),
        Some(json!({ "roles": ["admin"] })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = json_request(
        &app,
        Method::PUT,
        &format!("/api/v1/admin/users/{}/roles", created_admin.user_id),
        Some(&admin_tok),
        Some(json!({ "roles": ["staff"] })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Block customer -> revokes sessions immediately; unblock -> allows login again
    let (st, block_body) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/users/{cust_id}/block"),
        Some(&admin_tok),
        Some(json!({ "reason": "Chargeback dispute" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let blocked_detail: AdminUserDetailResponse = serde_json::from_value(block_body).unwrap();
    assert!(blocked_detail.user.blocked_at.is_some());
    assert_eq!(blocked_detail.active_sessions_count, 0);

    let (st, _) = json_request(&app, Method::GET, "/api/v1/me", Some(&cust_tok), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    let (st, unblock_body) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/users/{cust_id}/unblock"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let unblocked_detail: AdminUserDetailResponse = serde_json::from_value(unblock_body).unwrap();
    assert!(unblocked_detail.user.blocked_at.is_none());

    // Cursor pagination & allow-listed filters on admin users
    let (st, _) = json_request(
        &app,
        Method::GET,
        "/api/v1/admin/users?limit=500",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, p1_val) = json_request(
        &app,
        Method::GET,
        "/api/v1/admin/users?limit=1",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let p1: AdminUsersListResponse = serde_json::from_value(p1_val).unwrap();
    assert_eq!(p1.users.len(), 1);
    let cursor = p1.next_cursor.expect("expected next_cursor when limit=1");

    let (st, p2_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/admin/users?limit=1&cursor={cursor}"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let p2: AdminUsersListResponse = serde_json::from_value(p2_val).unwrap();
    assert_eq!(p2.users.len(), 1);
    assert_ne!(p1.users[0].id, p2.users[0].id);

    // Filter by role=staff & search
    let (st, staff_list_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/admin/users?role=staff&q={staff_email}"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let staff_list: AdminUsersListResponse = serde_json::from_value(staff_list_val).unwrap();
    assert_eq!(staff_list.users.len(), 1);
    assert_eq!(staff_list.users[0].id, staff_id);

    // Audit log filter + cursor
    let (st, logs_val) = json_request(
        &app,
        Method::GET,
        &format!(
            "/api/v1/admin/audit-logs?action=admin.user_blocked&actor_user_id={}",
            created_admin.user_id
        ),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let logs: AuditLogsListResponse = serde_json::from_value(logs_val).unwrap();
    assert!(!logs.entries.is_empty());
    assert_eq!(logs.entries[0].action, "admin.user_blocked");

    cleanup_user(pool, cust_id, &cust_email).await;
    cleanup_user(pool, staff_id, &staff_email).await;
    cleanup_user(pool, created_admin.user_id, &admin_email).await;
}

#[tokio::test]
async fn address_constraints_enforced_at_postgres_level() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let email = format!("addr-chk-{}@rabistha.test", Uuid::new_v4());
    let user_id: Uuid =
        sqlx::query_scalar!("INSERT INTO users (email) VALUES ($1) RETURNING id", email)
            .fetch_one(&mut *tx)
            .await
            .unwrap();

    // Non-IN country rejected
    {
        let mut sp = sqlx::Acquire::begin(&mut *tx).await.unwrap();
        let err = sqlx::query(
            "INSERT INTO addresses (user_id, recipient_name, phone, line1, city, state, pincode, country) VALUES ($1, 'A', '9876543210', 'Line 1', 'Delhi', 'Delhi', '110001', 'US')",
        )
        .bind(user_id)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }

    // Two default addresses for same user rejected (23505)
    sqlx::query(
        "INSERT INTO addresses (user_id, recipient_name, phone, line1, city, state, pincode, is_default) VALUES ($1, 'A', '9876543210', 'Line 1', 'Delhi', 'Delhi', '110001', TRUE)",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .unwrap();

    {
        let mut sp = sqlx::Acquire::begin(&mut *tx).await.unwrap();
        let err = sqlx::query(
            "INSERT INTO addresses (user_id, recipient_name, phone, line1, city, state, pincode, is_default) VALUES ($1, 'B', '9876543211', 'Line 2', 'Delhi', 'Delhi', '110002', TRUE)",
        )
        .bind(user_id)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("23505")
        );
    }

    tx.rollback().await.unwrap();
}
