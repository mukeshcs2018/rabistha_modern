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
use tokio::sync::{Mutex as AsyncMutex, OnceCell};
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, openapi_spec},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::AppError,
    modules::{
        admin::dto::AdminUsersListResponse,
        auth::{
            email::{EmailMessage, EmailSender},
            password::PasswordService,
            service::create_or_promote_admin,
            totp::TotpService,
            turnstile::TurnstileVerifier,
        },
        catalog::dto::{AdminProductDetailResponse, AdminVariantResponse, CategoriesListResponse},
        shipping::dto::{
            AdminShippingOverviewResponse, BulkUpsertPincodesResponse, PincodeRuleResponse,
            ShippingQuoteResponse, ShippingSettingsResponse, ShippingZoneResponse,
        },
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();
// Serialize tests that mutate singleton `shipping_settings` in shared test PostgreSQL DB.
static SETTINGS_MUTATION_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL shipping tests");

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
    let email = format!("admin-ship-{}@rabistha.test", Uuid::new_v4());
    let password = "StrongAdminPassword!99";
    let pw = PasswordService::new(config.password_hash_concurrency);
    let totp = TotpService::new(config.totp_encryption_key);
    let created =
        create_or_promote_admin(pool, &pw, &totp, &email, "Shipping Admin", password.into())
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
) -> (String, String) {
    let email = format!("staff-ship-{}@rabistha.test", Uuid::new_v4());
    let password = "CustomerPass!987";

    email_sender.drain();
    let otp_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/otp/request",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "purpose": "signup",
            "turnstile_token": "ok"
        })),
    )
    .await;
    assert_eq!(otp_res.status(), StatusCode::ACCEPTED);
    let otp_code = extract_otp(&email_sender.drain()[0]);

    let signup_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": password,
            "full_name": "Ops Staff",
            "otp_code": otp_code,
            "turnstile_token": "ok",
            "client_type": "web"
        })),
    )
    .await;
    assert_eq!(signup_res.status(), StatusCode::CREATED);
    let cookie = extract_cookie_pair(signup_res.headers(), "rabistha_session").unwrap();
    (email, cookie)
}

async fn seed_garment_with_box(
    app: &Router,
    admin_cookie: &str,
    price_paise: i64,
    weight_grams: i32,
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
) -> Uuid {
    let cats_res = send_json(
        app,
        Method::GET,
        "/api/v1/categories",
        None,
        None,
        None,
        None,
    )
    .await;
    let cats: CategoriesListResponse = read_json(cats_res).await;
    let cat_id = cats.categories[0].id;

    let slug = format!("ship-garment-{}", Uuid::new_v4().simple());
    let prod_res = send_json(
        app,
        Method::POST,
        "/api/v1/admin/products",
        Some(admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "category_id": cat_id,
            "slug": slug,
            "title": "Shipping Test Suit",
            "allow_custom_size": true,
            "generic_name": "Women Suit Set",
            "net_quantity": 3,
            "material": "Cotton Silk",
            "care_instructions": "Dry clean only",
            "country_of_origin": "India",
            "manufacturer_details": "Rabistha Jaipur",
            "consumer_care_contact": "care@rabistha.in",
            "manufacture_month_year": "Jan 2027"
        })),
    )
    .await;
    assert_eq!(prod_res.status(), StatusCode::CREATED);
    let detail: AdminProductDetailResponse = read_json(prod_res).await;
    let prod_id = detail.product.id;

    let var_res = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/products/{prod_id}/variants"),
        Some(admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "sku": format!("RBS-SHIP-{}", Uuid::new_v4().simple()),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "M",
            "price_paise": price_paise,
            "mrp_paise": price_paise + 100_000,
            "stock_qty": 10,
            "weight_grams": weight_grams,
            "length_cm": length_cm,
            "width_cm": width_cm,
            "height_cm": height_cm,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(var_res.status(), StatusCode::CREATED);
    let var_body: AdminVariantResponse = read_json(var_res).await;

    let pub_res = send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{prod_id}"),
        Some(admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "status": "published" })),
    )
    .await;
    assert_eq!(pub_res.status(), StatusCode::OK);

    var_body.variant.id
}

#[tokio::test]
async fn openapi_and_shipping_postgres_constraints() {
    let pool = open_test_pool().await;
    let spec = openapi_spec();
    let serialized = serde_json::to_value(&spec).unwrap();
    let paths = serialized["paths"].as_object().unwrap();

    for required in [
        "/api/v1/shipping/quote",
        "/api/v1/admin/shipping",
        "/api/v1/admin/shipping/settings",
        "/api/v1/admin/shipping/zones",
        "/api/v1/admin/shipping/zones/{id}",
        "/api/v1/admin/shipping/pincodes/{pincode}",
        "/api/v1/admin/shipping/pincodes/bulk",
    ] {
        assert!(
            paths.contains_key(required),
            "missing OpenAPI path {required}"
        );
    }

    // Invalid delivery days (max < min) must be rejected by PostgreSQL CHECK
    let err_days = sqlx::query(
        "INSERT INTO shipping_rates (zone_code, zone_name, min_delivery_days, max_delivery_days) VALUES ($1, $2, 5, 3)",
    )
    .bind(format!("bad_{}", &Uuid::new_v4().simple().to_string()[..8]))
    .bind("Invalid Days Zone")
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_days.to_string().contains("shipping_rates_days_chk"));

    // Invalid pincode leading zero rejected by PostgreSQL CHECK
    let zone_id: Uuid = sqlx::query_scalar("SELECT id FROM shipping_rates LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let err_pin = sqlx::query("INSERT INTO pincodes (pincode, zone_id) VALUES ('012345', $1)")
        .bind(zone_id)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_pin.to_string().contains("pincodes_format_chk"));
}

#[tokio::test]
async fn shipping_quote_serviceability_volumetric_slabs_overrides_and_rbac() {
    let _guard = SETTINGS_MUTATION_LOCK.lock().await;
    let pool = open_test_pool().await;
    let database_url = std::env::var("DATABASE_URL").unwrap();
    let cfg = test_config(database_url);
    let (app, email_sender) = build_test_app(&pool, cfg.clone());
    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;

    // 1. Seed a variant with 650g actual vs 3600g volumetric (40x30x15 / 5000 = 3.6 kg)
    let variant_vol = seed_garment_with_box(
        &app,
        &admin_cookie,
        200_000,
        650,
        Some(40),
        Some(30),
        Some(15),
    )
    .await;

    // Invalid pincode -> 422 Validation
    let bad_pin = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "012345", "variant_id": variant_vol })),
    )
    .await;
    assert_eq!(bad_pin.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Seeded launch default (free shipping = 0) on serviceable Jaipur pincode 302001
    let free_res = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "pincode": "302001",
            "variant_id": variant_vol,
            "quantity": 1,
            "is_custom_size": true
        })),
    )
    .await;
    assert_eq!(free_res.status(), StatusCode::OK);
    let free_quote: ShippingQuoteResponse = read_json(free_res).await;
    assert!(free_quote.serviceable);
    assert_eq!(free_quote.shipping_paise, 0);
    assert!(free_quote.is_free_shipping);
    assert_eq!(free_quote.actual_weight_grams, 650);
    assert_eq!(free_quote.volumetric_weight_grams, 3600);
    assert_eq!(free_quote.billable_weight_grams, 3600);
    assert_eq!(free_quote.slabs_500g, 8);
    assert_eq!(free_quote.custom_tailoring_days_min, Some(5));
    assert_eq!(free_quote.custom_tailoring_days_max, Some(7));

    // Seeded blocked pincode 744301 -> refused clearly
    let blocked_res = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "744301", "variant_id": variant_vol })),
    )
    .await;
    assert_eq!(blocked_res.status(), StatusCode::OK);
    let blocked: ShippingQuoteResponse = read_json(blocked_res).await;
    assert!(!blocked.serviceable);
    assert!(blocked.message.contains("suspended"));

    // Unknown 6-digit Indian pincode -> refused clearly (no silent guess)
    let unknown_res = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "999999", "variant_id": variant_vol })),
    )
    .await;
    assert_eq!(unknown_res.status(), StatusCode::OK);
    let unknown: ShippingQuoteResponse = read_json(unknown_res).await;
    assert!(!unknown.serviceable);
    assert!(unknown.message.contains("999999"));

    // 2. Staff RBAC check: can GET /admin/shipping (shipping:read), denied PATCH/POST/PUT (403)
    let (staff_email, staff_cookie) = signup_customer_cookie(&app, &email_sender).await;
    let users_res = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/admin/users?q={staff_email}"),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    let users_body: AdminUsersListResponse = read_json(users_res).await;
    let staff_id = users_body.users[0].id;
    let role_res = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/admin/users/{staff_id}/roles"),
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "roles": ["staff"] })),
    )
    .await;
    assert_eq!(role_res.status(), StatusCode::OK);

    let staff_get = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/shipping",
        Some(&staff_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(staff_get.status(), StatusCode::OK);

    let staff_write = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/shipping/settings",
        Some(&staff_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "free_shipping_threshold_paise": 299_900 })),
    )
    .await;
    assert_eq!(staff_write.status(), StatusCode::FORBIDDEN);

    // 3. Admin creates dynamic paid zone + raises free threshold to ₹2,999 + tests overrides & bag quote
    let zone_code = format!("z_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let create_zone_res = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/shipping/zones",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "zone_code": zone_code,
            "zone_name": "Express Paid Test",
            "base_500g_paise": 10_000,
            "extra_500g_paise": 4_000,
            "min_delivery_days": 2,
            "max_delivery_days": 4,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(create_zone_res.status(), StatusCode::CREATED);
    let created_zone: ShippingZoneResponse = read_json(create_zone_res).await;
    let zone_id = created_zone.zone.id;

    // Raise threshold dynamically to ₹2,999
    let set_thresh_res = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/shipping/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "free_shipping_enabled": true,
            "free_shipping_threshold_paise": 299_900
        })),
    )
    .await;
    assert_eq!(set_thresh_res.status(), StatusCode::OK);
    let updated_settings: ShippingSettingsResponse = read_json(set_thresh_res).await;
    assert_eq!(
        updated_settings.settings.free_shipping_threshold_paise,
        299_900
    );

    // Upsert unique test pincode 981001 with override rate & days
    let upsert_res = send_json(
        &app,
        Method::PUT,
        "/api/v1/admin/shipping/pincodes/981001",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "city": "Testburg",
            "state": "Rajasthan",
            "zone_id": zone_id,
            "is_serviceable": true,
            "base_500g_override_paise": 12_000,
            "extra_500g_override_paise": 5_000,
            "delivery_days_override_min": 1,
            "delivery_days_override_max": 2
        })),
    )
    .await;
    assert_eq!(upsert_res.status(), StatusCode::OK);
    let pin_body: PincodeRuleResponse = read_json(upsert_res).await;
    assert_eq!(pin_body.pincode.pincode, "981001");

    // Quote 1x ₹2,000 variant (below ₹2,999 threshold): 8 slabs => 12,000 + 7*5,000 = 47,000 paise
    let paid_res = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "981001", "variant_id": variant_vol, "quantity": 1 })),
    )
    .await;
    let paid_quote: ShippingQuoteResponse = read_json(paid_res).await;
    assert!(paid_quote.serviceable);
    assert_eq!(paid_quote.standard_rate_paise, 47_000);
    assert_eq!(paid_quote.shipping_paise, 47_000);
    assert!(!paid_quote.is_free_shipping);
    assert_eq!(paid_quote.free_shipping_remaining_paise, Some(99_900));
    assert_eq!(paid_quote.delivery_days_min, Some(1));
    assert_eq!(paid_quote.delivery_days_max, Some(2));

    // Add 2 units to a guest bag (subtotal ₹4,000 >= ₹2,999) and quote entire bag without variant_id!
    let add_bag = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": variant_vol, "quantity": 2 })),
    )
    .await;
    assert_eq!(add_bag.status(), StatusCode::OK);
    let cart_cookie = extract_cookie_pair(add_bag.headers(), "rabistha_cart").unwrap();

    let bag_quote_res = send_json(
        &app,
        Method::POST,
        "/api/v1/shipping/quote",
        Some(&cart_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "981001" })),
    )
    .await;
    assert_eq!(bag_quote_res.status(), StatusCode::OK);
    let bag_quote: ShippingQuoteResponse = read_json(bag_quote_res).await;
    assert!(bag_quote.serviceable);
    assert_eq!(bag_quote.subtotal_paise, 400_000);
    assert_eq!(bag_quote.billable_weight_grams, 7200);
    assert_eq!(bag_quote.slabs_500g, 15);
    assert_eq!(bag_quote.standard_rate_paise, 12_000 + 14 * 5_000);
    assert_eq!(bag_quote.shipping_paise, 0);
    assert!(bag_quote.is_free_shipping);

    // Bulk import test
    let bulk_res = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/shipping/pincodes/bulk",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "entries": [
                { "pincode": "981002", "city": "BulkOne", "state": "Rajasthan", "zone_id": zone_id },
                { "pincode": "981003", "city": "BulkTwo", "state": "Rajasthan", "zone_id": zone_id, "is_serviceable": false, "blocked_reason": "Flood closure" }
            ]
        })),
    )
    .await;
    assert_eq!(bulk_res.status(), StatusCode::OK);
    let bulk_body: BulkUpsertPincodesResponse = read_json(bulk_res).await;
    assert_eq!(bulk_body.imported_count, 2);

    // Admin overview query works
    let overview_res = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/admin/shipping?q=98100&zone_id={zone_id}"),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(overview_res.status(), StatusCode::OK);
    let overview: AdminShippingOverviewResponse = read_json(overview_res).await;
    assert_eq!(overview.total_pincodes, 3);

    // Restore launch defaults cleanly & tidy test rows
    let restore = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/shipping/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "origin_pincode": "302001",
            "free_shipping_enabled": true,
            "free_shipping_threshold_paise": 0
        })),
    )
    .await;
    assert_eq!(restore.status(), StatusCode::OK);

    sqlx::query("DELETE FROM pincodes WHERE pincode IN ('981001', '981002', '981003')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM shipping_rates WHERE id = $1")
        .bind(zone_id)
        .execute(&pool)
        .await
        .unwrap();
}
