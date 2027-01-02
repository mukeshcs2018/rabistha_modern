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
    app::build_app,
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::AppError,
    modules::{
        auth::{
            email::{EmailMessage, EmailSender},
            password::PasswordService,
            service::create_or_promote_admin,
            totp::TotpService,
            turnstile::TurnstileVerifier,
        },
        catalog::dto::{AdminProductDetailResponse, AdminVariantResponse, CategoriesListResponse},
        tax::dto::{
            AdminTaxOverviewResponse, CustomWorkTaxModeDto, ShippingTaxModeDto, SupplyTypeDto,
            TaxPreviewResponse, TaxRuleResponse, TaxSettingsResponse,
        },
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();
static TAX_MUTATION_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL tax tests");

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
    let email = format!("admin-tax-{}@rabistha.test", Uuid::new_v4());
    let password = "StrongAdminPassword!99";
    let pw = PasswordService::new(config.password_hash_concurrency);
    let totp = TotpService::new(config.totp_encryption_key);
    let created = create_or_promote_admin(pool, &pw, &totp, &email, "Tax Admin", password.into())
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

async fn signup_user_cookie(app: &Router, email_sender: &MemoryEmailSender) -> (String, String) {
    let email = format!("staff-tax-{}@rabistha.test", Uuid::new_v4());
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
            "full_name": "Tax Staff",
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

async fn seed_garment_variant(
    app: &Router,
    admin_cookie: &str,
    price_paise: i64,
    allow_custom_size: bool,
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

    let slug = format!("tax-garment-{}", Uuid::new_v4().simple());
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
            "title": "Tax Boundary Kurta Set",
            "allow_custom_size": allow_custom_size,
            "generic_name": "Women Suit Set",
            "net_quantity": 3,
            "material": "Handloom Linen",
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
            "sku": format!("RBS-TAX-{}", Uuid::new_v4().simple()),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "M",
            "price_paise": price_paise,
            "mrp_paise": price_paise + 100_000,
            "stock_qty": 10,
            "weight_grams": 500,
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
async fn tax_preview_computes_intra_inter_and_rejects_ambiguous_discounted_or_custom_prices() {
    let _guard = TAX_MUTATION_LOCK.lock().await;
    let pool = open_test_pool().await;
    let cfg = test_config(std::env::var("DATABASE_URL").unwrap());
    let (app, email_sender) = build_test_app(&pool, cfg.clone());

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let v_2625 = seed_garment_variant(&app, &admin_cookie, 262_500, false).await;
    let v_2951 = seed_garment_variant(&app, &admin_cookie, 295_001, false).await;
    let v_3200 = seed_garment_variant(&app, &admin_cookie, 320_000, false).await;
    let v_2400_custom = seed_garment_variant(&app, &admin_cookie, 240_000, true).await;

    // 1. Intra-state (302001 Jaipur, Rajasthan 08) at exact Rs 2,625.00 inclusive -> 5% (CGST + SGST)
    let intra_res = send_json(
        &app,
        Method::POST,
        "/api/v1/tax/preview",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "pincode": "302001",
            "variant_id": v_2625,
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(intra_res.status(), StatusCode::OK);
    let intra: TaxPreviewResponse = read_json(intra_res).await;
    assert_eq!(intra.supply_type, SupplyTypeDto::IntraState);
    assert_eq!(intra.seller_state_code, "08");
    assert_eq!(intra.destination_state_code.as_deref(), Some("08"));
    assert_eq!(intra.lines[0].gst_rate_bps, 500);
    assert_eq!(intra.total_taxable_paise, 250_000);
    assert_eq!(intra.total_cgst_paise, 6_250);
    assert_eq!(intra.total_sgst_paise, 6_250);
    assert_eq!(intra.total_igst_paise, 0);
    assert_eq!(intra.total_gst_paise, 12_500);

    // 2. Inter-state (110001 New Delhi, Delhi 07) at Rs 2,950.01 inclusive -> 18% IGST
    let inter_res = send_json(
        &app,
        Method::POST,
        "/api/v1/tax/preview",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "pincode": "110001",
            "variant_id": v_2951,
            "quantity": 1
        })),
    )
    .await;
    assert_eq!(inter_res.status(), StatusCode::OK);
    let inter: TaxPreviewResponse = read_json(inter_res).await;
    assert_eq!(inter.supply_type, SupplyTypeDto::InterState);
    assert_eq!(inter.destination_state_code.as_deref(), Some("07"));
    assert_eq!(inter.lines[0].gst_rate_bps, 1800);
    assert_eq!(inter.total_cgst_paise, 0);
    assert_eq!(inter.total_sgst_paise, 0);
    assert_eq!(inter.total_igst_paise, inter.total_gst_paise);
    assert_eq!(inter.total_taxable_paise + inter.total_gst_paise, 295_001);

    // 3. Discount pushing Rs 3,200 garment down by Rs 400 into Rs 2,800 (ambiguous band) is rejected (422)
    let disc_amb_res = send_json(
        &app,
        Method::POST,
        "/api/v1/tax/preview",
        None,
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "pincode": "110001",
            "variant_id": v_3200,
            "quantity": 1,
            "per_piece_discount_paise": 40_000
        })),
    )
    .await;
    assert_eq!(disc_amb_res.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 4. Customer adds custom-size +15% garment (Rs 2,400 + 15% = Rs 2,760 -> ambiguous band!)
    let (_cust_email, cust_cookie) = signup_user_cookie(&app, &email_sender).await;
    let add_res = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/items",
        Some(&cust_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": v_2400_custom,
            "quantity": 1,
            "is_custom_size": true,
            "measurements": {
                "bust_in": 44.0,
                "waist_in": 37.0,
                "hip_in": 46.0,
                "shoulder_in": 16.0,
                "sleeve_length_in": 17.0,
                "top_length_in": 42.0,
                "bottom_length_in": 39.0
            }
        })),
    )
    .await;
    assert_eq!(add_res.status(), StatusCode::OK);

    // Under default IncludedInGarment mode, 276_000 is rejected at tax preview / checkout
    let custom_amb_res = send_json(
        &app,
        Method::POST,
        "/api/v1/tax/preview",
        Some(&cust_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "110001" })),
    )
    .await;
    assert_eq!(custom_amb_res.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Switch custom_work_tax_mode to separate_18 in Admin -> base 240_000 (5%) + surcharge 36_000 (18%) succeeds
    let switch_res = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Rabistha (Legal Name Pending Confirmation)",
            "gstin": null,
            "registered_address": "Jaipur, Rajasthan, India (Address Pending Confirmation)",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "separate_18"
        })),
    )
    .await;
    assert_eq!(switch_res.status(), StatusCode::OK);

    let sep_res = send_json(
        &app,
        Method::POST,
        "/api/v1/tax/preview",
        Some(&cust_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "pincode": "110001" })),
    )
    .await;
    assert_eq!(sep_res.status(), StatusCode::OK);
    let sep: TaxPreviewResponse = read_json(sep_res).await;
    assert_eq!(sep.custom_work_tax_mode, CustomWorkTaxModeDto::Separate18);
    assert_eq!(sep.lines[0].gst_rate_bps, 500);
    assert!(sep.lines[0].surcharge_separate_gst_paise > 0);
    assert_eq!(sep.total_taxable_paise + sep.total_gst_paise, 276_000);

    // Restore default custom_work_tax_mode cleanly
    let restore_res = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Rabistha (Legal Name Pending Confirmation)",
            "gstin": null,
            "registered_address": "Jaipur, Rajasthan, India (Address Pending Confirmation)",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "included_in_garment"
        })),
    )
    .await;
    assert_eq!(restore_res.status(), StatusCode::OK);
}

#[tokio::test]
async fn admin_tax_rbac_gstin_validation_and_effective_dated_rules_work() {
    let _guard = TAX_MUTATION_LOCK.lock().await;
    let pool = open_test_pool().await;
    let cfg = test_config(std::env::var("DATABASE_URL").unwrap());
    let (app, email_sender) = build_test_app(&pool, cfg.clone());

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (staff_email, staff_cookie) = signup_user_cookie(&app, &email_sender).await;

    // Assign staff role via SQLx (user has tax:read, NOT tax:write)
    let staff_uid: Uuid = sqlx::query_scalar!(
        "SELECT id FROM users WHERE LOWER(email) = LOWER($1)",
        staff_email
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let staff_role_id: i64 = sqlx::query_scalar!("SELECT id FROM roles WHERE name = 'staff'")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO user_roles (user_id, role_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        staff_uid,
        staff_role_id
    )
    .execute(&pool)
    .await
    .unwrap();

    // Staff can read /admin/tax but cannot mutate settings
    let staff_get = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/tax",
        Some(&staff_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(staff_get.status(), StatusCode::OK);
    let overview: AdminTaxOverviewResponse = read_json(staff_get).await;
    assert_eq!(overview.settings.seller_state_code, "08");
    assert_eq!(
        overview.settings.shipping_tax_mode,
        ShippingTaxModeDto::Exempt
    );

    let staff_patch = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&staff_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Unauthorized Change",
            "gstin": null,
            "registered_address": "Jaipur",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "included_in_garment"
        })),
    )
    .await;
    assert_eq!(staff_patch.status(), StatusCode::FORBIDDEN);

    // Reject GSTIN whose 2-digit prefix mismatches seller_state_code (27 != 08)
    let bad_gstin = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Rabistha Atelier Private Limited",
            "gstin": "27AABCU9603R1ZM",
            "registered_address": "MI Road, Jaipur, Rajasthan 302001",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "included_in_garment"
        })),
    )
    .await;
    assert_eq!(bad_gstin.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Valid GSTIN matching Rajasthan 08 succeeds & records audit log
    let ok_gstin = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Rabistha Atelier Private Limited",
            "gstin": "08aabcu9603r1zm",
            "registered_address": "MI Road, Jaipur, Rajasthan 302001",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "included_in_garment"
        })),
    )
    .await;
    assert_eq!(ok_gstin.status(), StatusCode::OK);
    let updated: TaxSettingsResponse = read_json(ok_gstin).await;
    assert_eq!(updated.settings.gstin.as_deref(), Some("08AABCU9603R1ZM"));

    let audit_count: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM audit_log WHERE action = 'admin.tax.settings.updated'"
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap_or(0);
    assert!(audit_count >= 1);

    // Create future effective-dated rule and verify it can be toggled without affecting current effective rule
    let create_rule_res = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/tax/rules",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "rule_code": format!("future_{}", &Uuid::new_v4().simple().to_string()[..12]),
            "title": "Future Budget Rate Placeholder",
            "hsn_code": "6204",
            "threshold_taxable_paise": 300_000,
            "lower_rate_bps": 500,
            "upper_rate_bps": 1200,
            "effective_from": "2030-04-01T00:00:00Z",
            "effective_to": null,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(create_rule_res.status(), StatusCode::CREATED);
    let rule_body: TaxRuleResponse = read_json(create_rule_res).await;
    assert_eq!(rule_body.rule.ambiguous_inclusive_min_paise, Some(315_001));
    assert_eq!(rule_body.rule.ambiguous_inclusive_max_paise, Some(336_000));

    let patch_rule_res = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/tax/rules/{}", rule_body.rule.id),
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(patch_rule_res.status(), StatusCode::OK);
    let patched_rule: TaxRuleResponse = read_json(patch_rule_res).await;
    assert!(!patched_rule.rule.is_active);

    // Restore placeholder settings cleanly
    let restore = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/tax/settings",
        Some(&admin_cookie),
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "legal_name": "Rabistha (Legal Name Pending Confirmation)",
            "gstin": null,
            "registered_address": "Jaipur, Rajasthan, India (Address Pending Confirmation)",
            "seller_state_code": "08",
            "default_hsn_code": "6204",
            "invoice_prefix": "RBS",
            "shipping_tax_mode": "exempt",
            "custom_work_tax_mode": "included_in_garment"
        })),
    )
    .await;
    assert_eq!(restore.status(), StatusCode::OK);
}
