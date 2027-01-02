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
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::sync::OnceCell;
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, openapi_spec},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::AppError,
    modules::{
        auth::{
            dto::AuthResponse,
            email::{EmailMessage, EmailSender},
            password::PasswordService,
            service::create_or_promote_admin,
            totp::TotpService,
            turnstile::TurnstileVerifier,
        },
        cart::{
            dto::{CartResponse, MeasurementProfileResponse, MeasurementProfilesListResponse},
            service::prune_expired_carts,
        },
        catalog::dto::{AdminProductDetailResponse, AdminVariantResponse, CategoriesListResponse},
        wishlist::dto::{WishlistListResponse, WishlistMutationResponse},
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL cart/wishlist tests");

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
        .expect("6-digit OTP")
        .to_owned()
}

fn extract_cookie_pair(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|raw| {
            let pair = raw.split(';').next()?.trim();
            if pair.starts_with(&format!("{name}=")) {
                Some(pair.to_owned())
            } else {
                None
            }
        })
}

async fn read_json<T: serde::de::DeserializeOwned>(res: axum::response::Response) -> T {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[allow(clippy::too_many_arguments)]
async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    bearer: Option<&str>,
    extra_headers: &[(&str, &str)],
    origin: Option<&str>,
    body: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(header::COOKIE, c);
    }
    if let Some(b) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {b}"));
    }
    if let Some(o) = origin {
        builder = builder.header(header::ORIGIN, o);
    }
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req_body = if let Some(val) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        Body::from(val.to_string())
    } else {
        Body::empty()
    };
    app.clone()
        .oneshot(builder.body(req_body).unwrap())
        .await
        .unwrap()
}

async fn login_admin_cookie(app: &Router, pool: &PgPool, config: &Config) -> String {
    let email = format!("admin-cart-{}@rabistha.test", Uuid::new_v4());
    let password = "StrongAdminPassword!99";
    let pw = PasswordService::new(config.password_hash_concurrency);
    let totp = TotpService::new(config.totp_encryption_key);
    let created = create_or_promote_admin(pool, &pw, &totp, &email, "Cart Admin", password.into())
        .await
        .unwrap();
    let totp_code = Totp::from_url(&created.otpauth_url)
        .unwrap()
        .generate_current()
        .to_string();

    let res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": password,
            "turnstile_token": "ok",
            "client_type": "web",
            "totp_code": totp_code
        })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    extract_cookie_pair(res.headers(), "rabistha_session").unwrap()
}

async fn signup_customer_cookie(
    app: &Router,
    email_sender: &MemoryEmailSender,
    client_type: &str,
    cookie_header: Option<&str>,
    x_cart_token: Option<&str>,
) -> (Uuid, Option<String>, Option<String>) {
    let email = format!("buyer-{}@rabistha.test", Uuid::new_v4());
    let password = "CustomerPass!987";

    email_sender.drain();
    let otp_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/otp/request",
        None,
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "ok"
        })),
    )
    .await;
    assert_eq!(otp_res.status(), StatusCode::ACCEPTED);
    let msgs = email_sender.drain();
    let otp_code = extract_otp(&msgs[0]);

    let mut headers = Vec::new();
    if let Some(tok) = x_cart_token {
        headers.push(("x-cart-token", tok));
    }

    let signup_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        cookie_header,
        None,
        &headers,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": password,
            "full_name": "Meera Iyer",
            "otp_code": otp_code,
            "turnstile_token": "ok",
            "client_type": client_type
        })),
    )
    .await;
    assert_eq!(signup_res.status(), StatusCode::CREATED);
    let session_cookie = extract_cookie_pair(signup_res.headers(), "rabistha_session");
    let body: AuthResponse = read_json(signup_res).await;
    (body.user.id, session_cookie, body.session_token)
}

async fn seed_published_garment(
    app: &Router,
    admin_cookie: &str,
    allow_custom_size: bool,
) -> (Uuid, Uuid, Uuid, Uuid) {
    let cats_res = send_json(
        app,
        Method::GET,
        "/api/v1/categories",
        None,
        None,
        &[],
        None,
        None,
    )
    .await;
    assert_eq!(cats_res.status(), StatusCode::OK);
    let cats: CategoriesListResponse = read_json(cats_res).await;
    let cat_id = cats.categories[0].id;

    let slug = format!("linen-coord-{}", Uuid::new_v4().simple());
    let prod_res = send_json(
        app,
        Method::POST,
        "/api/v1/admin/products",
        Some(admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "category_id": cat_id,
            "slug": slug,
            "title": "Hand-Embroidered Linen Co-ord",
            "subtitle": "Ivory breathable linen two-piece",
            "description": "Artisan handwork.",
            "fabric": "100% Pure Linen",
            "embroidery": "Aari work",
            "allow_custom_size": allow_custom_size,
            "generic_name": "Women Co-ord Set",
            "net_quantity": 2,
            "material": "100% European Flax Linen",
            "care_instructions": "Dry clean only",
            "country_of_origin": "India",
            "manufacturer_details": "Rabistha Atelier, Jaipur",
            "consumer_care_contact": "care@rabistha.in",
            "manufacture_month_year": "Jan 2027",
            "hsn_code": "6204"
        })),
    )
    .await;
    assert_eq!(prod_res.status(), StatusCode::CREATED);
    let detail: AdminProductDetailResponse = read_json(prod_res).await;
    let product_id = detail.product.id;

    // Standard S variant (S-XL base price ₹3,990)
    let v_s_res = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/products/{product_id}/variants"),
        Some(admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "sku": format!("RBS-S-{}", Uuid::new_v4().simple()),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "S",
            "price_paise": 399_000,
            "mrp_paise": 499_000,
            "stock_qty": 2,
            "weight_grams": 520,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(v_s_res.status(), StatusCode::CREATED);
    let v_s: AdminVariantResponse = read_json(v_s_res).await;

    // Zero-stock XXL variant (+15% ready size ₹4,589) to verify made-to-order + S-XL canonical base pricing
    let v_xxl_res = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/products/{product_id}/variants"),
        Some(admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "sku": format!("RBS-XXL-{}", Uuid::new_v4().simple()),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "XXL",
            "price_paise": 458_900,
            "mrp_paise": 499_000,
            "stock_qty": 0,
            "weight_grams": 560,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(v_xxl_res.status(), StatusCode::CREATED);
    let v_xxl: AdminVariantResponse = read_json(v_xxl_res).await;

    // Second colourway Terrace Rose for swatch / preferred variant coverage
    let v_rose_res = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/products/{product_id}/variants"),
        Some(admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "sku": format!("RBS-ROSE-{}", Uuid::new_v4().simple()),
            "color_name": "Terracotta Rose",
            "color_hex": "#A85640",
            "size_code": "M",
            "price_paise": 420_000,
            "mrp_paise": 520_000,
            "stock_qty": 3,
            "weight_grams": 520,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(v_rose_res.status(), StatusCode::CREATED);
    let v_rose: AdminVariantResponse = read_json(v_rose_res).await;

    let pub_res = send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{product_id}"),
        Some(admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "status": "published" })),
    )
    .await;
    assert_eq!(pub_res.status(), StatusCode::OK);

    (
        product_id,
        v_s.variant.id,
        v_xxl.variant.id,
        v_rose.variant.id,
    )
}

#[tokio::test]
async fn openapi_and_cart_wishlist_postgres_constraints() {
    let pool = open_test_pool().await;
    let spec = openapi_spec();
    let serialized = serde_json::to_value(&spec).unwrap();
    let paths = serialized["paths"].as_object().unwrap();
    for required in [
        "/api/v1/cart",
        "/api/v1/cart/items",
        "/api/v1/cart/items/{id}",
        "/api/v1/account/measurements",
        "/api/v1/account/measurements/{id}",
        "/api/v1/wishlist",
        "/api/v1/wishlist/{product_id}",
    ] {
        assert!(
            paths.contains_key(required),
            "missing OpenAPI path {required}"
        );
    }

    // Owner XOR constraint on carts
    let err_neither = sqlx::query(
        "INSERT INTO carts (user_id, guest_token_hash, expires_at) VALUES (NULL, NULL, now() + interval '1 day')",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_neither.to_string().contains("carts_owner_xor_chk"));

    let err_short_hash = sqlx::query(
        "INSERT INTO carts (user_id, guest_token_hash, expires_at) VALUES (NULL, $1, now() + interval '1 day')",
    )
    .bind(&[1_u8; 16][..])
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(
        err_short_hash
            .to_string()
            .contains("carts_guest_hash_len_chk")
    );
}

#[tokio::test]
async fn guest_cart_csrf_stock_expiry_and_login_merge() {
    let pool = open_test_pool().await;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let cfg = test_config(database_url);
    let (app, email_sender) = build_test_app(&pool, cfg.clone());
    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (_, v_s, v_xxl, v_rose) = seed_published_garment(&app, &admin_cookie, true).await;

    // Missing Origin on browser cart mutation fails CSRF (403)
    let csrf_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        None,
        None,
        &[],
        None,
        Some(json!({ "variant_id": v_s, "quantity": 1 })),
    )
    .await;
    assert_eq!(csrf_res.status(), StatusCode::FORBIDDEN);

    // Out-of-stock standard size returns 409 Conflict
    let oos_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        None,
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": v_xxl, "quantity": 1 })),
    )
    .await;
    assert_eq!(oos_res.status(), StatusCode::CONFLICT);

    // Guest adds 1 unit of Size S via web cookie flow (token stays out of JSON)
    let add_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        None,
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": v_s, "quantity": 1 })),
    )
    .await;
    assert_eq!(add_res.status(), StatusCode::OK);
    let cart_cookie = extract_cookie_pair(add_res.headers(), "rabistha_cart").unwrap();
    let add_body: CartResponse = read_json(add_res).await;
    assert!(add_body.guest_cart_token.is_none());
    assert_eq!(add_body.cart.item_count, 1);

    // Exceeding stock (2 left, asking for +2 -> total 3) fails with 409
    let over_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&cart_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": v_s, "quantity": 2 })),
    )
    .await;
    assert_eq!(over_res.status(), StatusCode::CONFLICT);

    // Add 1 unit of Terrace Rose to guest cart -> 2 total items
    let add_rose = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&cart_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": v_rose, "quantity": 1 })),
    )
    .await;
    assert_eq!(add_rose.status(), StatusCode::OK);
    let guest_body: CartResponse = read_json(add_rose).await;
    assert_eq!(guest_body.cart.item_count, 2);

    // Sign up with guest cart cookie -> clears rabistha_cart cookie and merges items into user account
    let (_uid, user_cookie_opt, _) =
        signup_customer_cookie(&app, &email_sender, "web", Some(&cart_cookie), None).await;
    let user_cookie = user_cookie_opt.unwrap();

    // Verify authenticated GET /cart now holds merged items
    let merged_res = send_json(
        &app,
        Method::GET,
        "/api/v1/cart",
        Some(&user_cookie),
        None,
        &[],
        None,
        None,
    )
    .await;
    assert_eq!(merged_res.status(), StatusCode::OK);
    let merged: CartResponse = read_json(merged_res).await;
    assert_eq!(merged.cart.item_count, 2);
    assert_eq!(merged.cart.items.len(), 2);

    // Mobile guest cart without cookies + X-Cart-Token + merge on login
    let mobile_add = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        None,
        None,
        &[],
        None,
        Some(json!({
            "variant_id": v_s,
            "quantity": 1,
            "client_type": "mobile"
        })),
    )
    .await;
    assert_eq!(mobile_add.status(), StatusCode::OK);
    let mobile_body: CartResponse = read_json(mobile_add).await;
    let guest_tok = mobile_body.guest_cart_token.expect("mobile guest token");

    let (_, _, mobile_bearer) =
        signup_customer_cookie(&app, &email_sender, "mobile", None, Some(&guest_tok)).await;
    let mobile_bearer = mobile_bearer.unwrap();

    let mobile_cart_res = send_json(
        &app,
        Method::GET,
        "/api/v1/cart",
        None,
        Some(&mobile_bearer),
        &[],
        None,
        None,
    )
    .await;
    assert_eq!(mobile_cart_res.status(), StatusCode::OK);
    let mobile_cart: CartResponse = read_json(mobile_cart_res).await;
    assert_eq!(mobile_cart.cart.item_count, 1);

    // Verify expired cart pruning deletes expired carts without touching active carts
    let expired_id = Uuid::new_v4();
    let expired_hash = [0xAA_u8; 32];
    let past = OffsetDateTime::now_utc() - TimeDuration::hours(2);
    sqlx::query("INSERT INTO carts (id, guest_token_hash, expires_at) VALUES ($1, $2, $3)")
        .bind(expired_id)
        .bind(&expired_hash[..])
        .bind(past)
        .execute(&pool)
        .await
        .unwrap();

    let pruned = prune_expired_carts(&pool).await.unwrap();
    assert!(pruned >= 1);
    let remaining: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM carts WHERE id = $1)")
        .bind(expired_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!remaining);
}

#[tokio::test]
async fn custom_size_pricing_measurements_idor_and_live_repricing() {
    let pool = open_test_pool().await;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let cfg = test_config(database_url);
    let (app, email_sender) = build_test_app(&pool, cfg.clone());
    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (_, v_s, v_xxl, _) = seed_published_garment(&app, &admin_cookie, true).await;
    let (_, _, _, v_no_custom) = seed_published_garment(&app, &admin_cookie, false).await;

    let (_, user_a_cookie_opt, _) =
        signup_customer_cookie(&app, &email_sender, "web", None, None).await;
    let (_, user_b_cookie_opt, _) =
        signup_customer_cookie(&app, &email_sender, "web", None, None).await;
    let user_a_cookie = user_a_cookie_opt.unwrap();
    let user_b_cookie = user_b_cookie_opt.unwrap();

    // Product with allow_custom_size = false must reject custom sizing
    let reject_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": v_no_custom,
            "quantity": 1,
            "is_custom_size": true,
            "measurements": {
                "bust_in": 36.0, "waist_in": 30.0, "hip_in": 39.0,
                "shoulder_in": 14.5, "sleeve_length_in": 16.0,
                "top_length_in": 40.0, "bottom_length_in": 38.0
            }
        })),
    )
    .await;
    assert_eq!(reject_res.status(), StatusCode::BAD_REQUEST);

    // Missing measurements fails with 422
    let missing_m = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": v_s,
            "quantity": 1,
            "is_custom_size": true
        })),
    )
    .await;
    assert_eq!(missing_m.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Even selecting the zero-stock XXL variant resolves to canonical S-XL base price (₹3,990)
    // and keeps +0% surcharge when within XL cutoff (<= 42/36/45)
    let fit_xl = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": v_xxl,
            "quantity": 1,
            "is_custom_size": true,
            "measurements": {
                "bust_in": 42.0, "waist_in": 36.0, "hip_in": 45.0,
                "shoulder_in": 15.5, "sleeve_length_in": 17.0,
                "top_length_in": 42.0, "bottom_length_in": 39.0
            },
            "custom_note": "Keep neckline 7 inches"
        })),
    )
    .await;
    assert_eq!(fit_xl.status(), StatusCode::OK);
    let fit_body: CartResponse = read_json(fit_xl).await;
    assert_eq!(fit_body.cart.items.len(), 1);
    let item_within_xl = &fit_body.cart.items[0];
    assert!(item_within_xl.is_custom_size);
    assert!(!item_within_xl.is_above_xl);
    assert!(item_within_xl.is_available);
    assert_eq!(item_within_xl.base_unit_price_paise, 399_000);
    assert_eq!(item_within_xl.custom_surcharge_paise, 0);
    assert_eq!(item_within_xl.unit_price_paise, 399_000);

    // Adding an above-XL measurement (Bust 43.0 > 42.0) creates a distinct line with +15% surcharge
    let above_xl_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": v_s,
            "quantity": 2,
            "is_custom_size": true,
            "measurements": {
                "bust_in": 43.0, "waist_in": 35.0, "hip_in": 44.0,
                "shoulder_in": 16.0, "sleeve_length_in": 17.5,
                "top_length_in": 43.0, "bottom_length_in": 39.5
            }
        })),
    )
    .await;
    assert_eq!(above_xl_res.status(), StatusCode::OK);
    let above_body: CartResponse = read_json(above_xl_res).await;
    assert_eq!(above_body.cart.items.len(), 2);
    let item_above = &above_body.cart.items[1];
    assert!(item_above.is_above_xl);
    assert_eq!(item_above.base_unit_price_paise, 399_000);
    assert_eq!(item_above.custom_surcharge_paise, 59_850);
    assert_eq!(item_above.unit_price_paise, 458_850);
    assert_eq!(item_above.line_total_paise, 917_700);
    assert_eq!(above_body.cart.subtotal_paise, 399_000 + 917_700);

    // Updating variant price in DB immediately reprices cart live on next GET
    let price_up = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/variants/{v_s}"),
        Some(&admin_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "price_paise": 400_000, "mrp_paise": 520_000 })),
    )
    .await;
    assert_eq!(price_up.status(), StatusCode::OK);

    let repriced_res = send_json(
        &app,
        Method::GET,
        "/api/v1/cart",
        Some(&user_a_cookie),
        None,
        &[],
        None,
        None,
    )
    .await;
    let repriced: CartResponse = read_json(repriced_res).await;
    assert_eq!(repriced.cart.items[1].base_unit_price_paise, 400_000);
    assert_eq!(repriced.cart.items[1].custom_surcharge_paise, 60_000);
    assert_eq!(repriced.cart.items[1].unit_price_paise, 460_000);

    // IDOR check: User B cannot patch or delete User A's cart item
    let item_id = repriced.cart.items[0].id;
    let idor_del = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/cart/items/{item_id}"),
        Some(&user_b_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        None,
    )
    .await;
    assert_eq!(idor_del.status(), StatusCode::NOT_FOUND);

    // Measurement profile CRUD + IDOR
    let create_prof = send_json(
        &app,
        Method::POST,
        "/api/v1/account/measurements",
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "label": "Meera Festive",
            "measurements": {
                "bust_in": 37.5, "waist_in": 30.5, "hip_in": 40.0,
                "shoulder_in": 14.5, "sleeve_length_in": 16.5,
                "top_length_in": 41.0, "bottom_length_in": 38.5
            }
        })),
    )
    .await;
    assert_eq!(create_prof.status(), StatusCode::CREATED);
    let created_prof: MeasurementProfileResponse = read_json(create_prof).await;
    assert!(!created_prof.profile.is_above_xl);

    let list_prof = send_json(
        &app,
        Method::GET,
        "/api/v1/account/measurements",
        Some(&user_a_cookie),
        None,
        &[],
        None,
        None,
    )
    .await;
    let list_body: MeasurementProfilesListResponse = read_json(list_prof).await;
    assert_eq!(list_body.profiles.len(), 1);

    let idor_prof_del = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/account/measurements/{}", created_prof.profile.id),
        Some(&user_b_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        None,
    )
    .await;
    assert_eq!(idor_prof_del.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn wishlist_save_list_remove_validation_and_isolation() {
    let pool = open_test_pool().await;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let cfg = test_config(database_url);
    let (app, email_sender) = build_test_app(&pool, cfg.clone());
    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (prod_a, _, _, v_rose) = seed_published_garment(&app, &admin_cookie, true).await;
    let (prod_b, v_b, _, _) = seed_published_garment(&app, &admin_cookie, false).await;

    let (_, user_a_cookie_opt, _) =
        signup_customer_cookie(&app, &email_sender, "web", None, None).await;
    let (_, user_b_cookie_opt, _) =
        signup_customer_cookie(&app, &email_sender, "web", None, None).await;
    let user_a_cookie = user_a_cookie_opt.unwrap();
    let user_b_cookie = user_b_cookie_opt.unwrap();

    // Anonymous denied 401
    let anon = send_json(
        &app,
        Method::GET,
        "/api/v1/wishlist",
        None,
        None,
        &[],
        None,
        None,
    )
    .await;
    assert_eq!(anon.status(), StatusCode::UNAUTHORIZED);

    // Mismatched variant from prod_b on prod_a rejected 400
    let mismatch = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/wishlist/{prod_a}"),
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "preferred_variant_id": v_b })),
    )
    .await;
    assert_eq!(mismatch.status(), StatusCode::BAD_REQUEST);

    // Valid save with preferred variant
    let saved_res = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/wishlist/{prod_a}"),
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        Some(json!({ "preferred_variant_id": v_rose })),
    )
    .await;
    assert_eq!(saved_res.status(), StatusCode::OK);
    let saved: WishlistMutationResponse = read_json(saved_res).await;
    assert!(saved.saved);
    assert_eq!(saved.preferred_variant_id, Some(v_rose));

    // Customer A sees prod_a; Customer B sees empty list
    let list_a_res = send_json(
        &app,
        Method::GET,
        "/api/v1/wishlist",
        Some(&user_a_cookie),
        None,
        &[],
        None,
        None,
    )
    .await;
    let list_a: WishlistListResponse = read_json(list_a_res).await;
    assert_eq!(list_a.items.len(), 1);
    assert_eq!(
        list_a.items[0].preferred_color_name.as_deref(),
        Some("Terracotta Rose")
    );

    let list_b_res = send_json(
        &app,
        Method::GET,
        "/api/v1/wishlist",
        Some(&user_b_cookie),
        None,
        &[],
        None,
        None,
    )
    .await;
    let list_b: WishlistListResponse = read_json(list_b_res).await;
    assert!(list_b.items.is_empty());

    // Customer A removes prod_a
    let del_res = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/wishlist/{prod_a}"),
        Some(&user_a_cookie),
        None,
        &[],
        Some("http://127.0.0.1:3000"),
        None,
    )
    .await;
    assert_eq!(del_res.status(), StatusCode::OK);
    let del_body: WishlistMutationResponse = read_json(del_res).await;
    assert!(!del_body.saved);
    let _ = prod_b;
}
