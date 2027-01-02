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
        auth::{
            dto::AuthResponse,
            email::{EmailMessage, EmailSender},
            password::PasswordService,
            service::create_or_promote_admin,
            totp::TotpService,
            turnstile::TurnstileVerifier,
        },
        catalog::dto::{
            AdminProductDetailResponse, AdminVariantResponse, CategoriesListResponse,
            PublicProductLookupResponse, PublicProductsListResponse,
        },
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL catalog tests");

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

async fn signup_mobile(
    app: &Router,
    emails: &MemoryEmailSender,
    prefix: &str,
) -> (Uuid, String, String) {
    let email = format!("{prefix}-{}@rabistha.test", Uuid::new_v4());
    let (s, _) = json_request(
        app,
        Method::POST,
        "/api/v1/auth/otp/request",
        None,
        Some(json!({ "email": email, "purpose": "signup", "turnstile_token": "ok" })),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let code = extract_otp(&emails.drain()[0]);

    let (s, body) = json_request(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "email": email,
            "password": "CatalogPassword#2027",
            "full_name": "Catalog Tester",
            "otp_code": code,
            "turnstile_token": "ok",
            "client_type": "mobile"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let auth: AuthResponse = serde_json::from_value(body).unwrap();
    (auth.user.id, email, auth.session_token.unwrap())
}

async fn provision_staff_token(
    pool: &PgPool,
    app: &Router,
    emails: &MemoryEmailSender,
) -> ((Uuid, String), (Uuid, String, String)) {
    let admin_email = format!("cat-admin-{}@rabistha.test", Uuid::new_v4());
    let admin_pw = "CatalogAdmin#2027";
    let admin = create_or_promote_admin(
        pool,
        &PasswordService::new(1),
        &TotpService::new([0x42_u8; 32]),
        &admin_email,
        "Catalog Admin",
        admin_pw.to_owned(),
    )
    .await
    .unwrap();
    let totp = Totp::from_url(&admin.otpauth_url).unwrap();
    let (s, body) = json_request(
        app,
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
    assert_eq!(s, StatusCode::OK);
    let admin_tok = serde_json::from_value::<AuthResponse>(body)
        .unwrap()
        .session_token
        .unwrap();

    let (staff_id, staff_email, staff_tok) = signup_mobile(app, emails, "cat-staff").await;
    let (s, _) = json_request(
        app,
        Method::PUT,
        &format!("/api/v1/admin/users/{staff_id}/roles"),
        Some(&admin_tok),
        Some(json!({ "roles": ["staff"] })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    (
        (admin.user_id, admin_email),
        (staff_id, staff_email, staff_tok),
    )
}

async fn cleanup_catalog_test(pool: &PgPool, product_ids: &[Uuid], users: &[(Uuid, &str)]) {
    for pid in product_ids {
        let _ = sqlx::query!("DELETE FROM products WHERE id = $1", pid)
            .execute(pool)
            .await;
    }
    for (uid, email) in users {
        let _ = sqlx::query!("DELETE FROM audit_log WHERE actor_user_id = $1", uid)
            .execute(pool)
            .await;
        let _ = sqlx::query!("DELETE FROM users WHERE id = $1", uid)
            .execute(pool)
            .await;
        let _ = sqlx::query!(
            "DELETE FROM otp_codes WHERE email = $1",
            email.to_ascii_lowercase()
        )
        .execute(pool)
        .await;
    }
}

#[tokio::test]
async fn openapi_and_seeded_categories_match_owner_scope() {
    let json = serde_json::to_value(openapi_spec()).unwrap();
    let paths = json.get("paths").and_then(Value::as_object).unwrap();
    for expected in [
        "/api/v1/categories",
        "/api/v1/products",
        "/api/v1/products/{slug}",
        "/api/v1/admin/categories",
        "/api/v1/admin/categories/{id}",
        "/api/v1/admin/products",
        "/api/v1/admin/products/{id}",
        "/api/v1/admin/products/{id}/variants",
        "/api/v1/admin/variants/{variant_id}",
    ] {
        assert!(
            paths.contains_key(expected),
            "missing OpenAPI path {expected}"
        );
    }

    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let (app, _) = build_test_app(pool, test_config(std::env::var("DATABASE_URL").unwrap()));

    let (status, val) = json_request(&app, Method::GET, "/api/v1/categories", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let cats: CategoriesListResponse = serde_json::from_value(val).unwrap();
    let slugs: Vec<&str> = cats.categories.iter().map(|c| c.slug.as_str()).collect();
    for required in ["co-ord-sets", "suits", "dresses", "bridal-co-ords"] {
        assert!(
            slugs.contains(&required),
            "missing seeded category {required}"
        );
    }
    for excluded in ["jumpsuits", "ethnic", "western"] {
        assert!(
            !slugs.contains(&excluded),
            "unexpected excluded category {excluded}"
        );
    }
}

#[tokio::test]
async fn compliance_gate_ambiguous_gst_and_authentic_30d_discount_pricing() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let (app, emails) = build_test_app(pool, test_config(std::env::var("DATABASE_URL").unwrap()));

    let (cust_id, cust_email, cust_tok) = signup_mobile(&app, &emails, "cat-cust").await;
    let ((admin_id, admin_email), (staff_id, staff_email, staff_tok)) =
        provision_staff_token(pool, &app, &emails).await;

    // Customer cannot create draft products
    let (_, cats_val) = json_request(&app, Method::GET, "/api/v1/categories", None, None).await;
    let cats: CategoriesListResponse = serde_json::from_value(cats_val).unwrap();
    let coord_cat = cats
        .categories
        .iter()
        .find(|c| c.slug == "co-ord-sets")
        .unwrap();

    let suffix = Uuid::new_v4().simple().to_string();
    let slug = format!("linen-chikan-coord-{suffix}");
    let (st, _) = json_request(
        &app,
        Method::POST,
        "/api/v1/admin/products",
        Some(&cust_tok),
        Some(json!({
            "category_id": coord_cat.id,
            "slug": slug,
            "title": "Linen Chikan Co-ord Set"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Staff creates draft product
    let (st, created_val) = json_request(
        &app,
        Method::POST,
        "/api/v1/admin/products",
        Some(&staff_tok),
        Some(json!({
            "category_id": coord_cat.id,
            "slug": slug,
            "title": "Linen Chikan Co-ord Set",
            "subtitle": "Breathable hand-embroidered two-piece co-ord",
            "fabric": "100% European Linen",
            "embroidery": "Hand Chikankari",
            "allow_custom_size": true,
            "is_featured": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let created: AdminProductDetailResponse = serde_json::from_value(created_val).unwrap();
    let pid = created.product.id;
    assert!(!created.product.compliance.publishable);

    // Publishing without disclosures & variants fails with 422
    let (st, err_val) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{pid}"),
        Some(&staff_tok),
        Some(json!({ "status": "published" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let err: ErrorEnvelope = serde_json::from_value(err_val).unwrap();
    let fields = err.error.fields.unwrap();
    assert!(fields.contains_key("generic_name"));
    assert!(fields.contains_key("variants"));

    // Ambiguous GST inclusive band (Rs 2,625.01 - Rs 2,950.00 -> 262501..=295000) rejected
    let (st, err_val) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/products/{pid}/variants"),
        Some(&staff_tok),
        Some(json!({
            "sku": format!("SKU-AMB-{suffix}"),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "S",
            "price_paise": 280_000,
            "mrp_paise": 320_000,
            "stock_qty": 4
        })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let amb_err: ErrorEnvelope = serde_json::from_value(err_val).unwrap();
    assert!(amb_err.error.fields.unwrap().contains_key("price_paise"));

    // Create two valid color variants: Ivory S (Rs 3,800) & Terracotta M (Rs 4,000)
    let (st, v1_val) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/products/{pid}/variants"),
        Some(&staff_tok),
        Some(json!({
            "sku": format!("SKU-IVORY-S-{suffix}"),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "S",
            "price_paise": 380_000,
            "mrp_paise": 420_000,
            "stock_qty": 5
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let v1: AdminVariantResponse = serde_json::from_value(v1_val).unwrap();
    assert!(v1.variant.compare_at_price_paise.is_none());

    let (st, v2_val) = json_request(
        &app,
        Method::POST,
        &format!("/api/v1/admin/products/{pid}/variants"),
        Some(&staff_tok),
        Some(json!({
            "sku": format!("SKU-TERRA-M-{suffix}"),
            "color_name": "Terracotta",
            "color_hex": "#8B4A39",
            "size_code": "M",
            "price_paise": 400_000,
            "mrp_paise": 420_000,
            "stock_qty": 3
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let v2: AdminVariantResponse = serde_json::from_value(v2_val).unwrap();

    // Legitimate price reduction: 380_000 -> 320_000 sets compare_at = Some(380_000)
    let (st, v1_upd_val) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/variants/{}", v1.variant.id),
        Some(&staff_tok),
        Some(json!({ "price_paise": 320_000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let v1_upd: AdminVariantResponse = serde_json::from_value(v1_upd_val).unwrap();
    assert_eq!(v1_upd.variant.compare_at_price_paise, Some(380_000));

    // Hike-then-fake-discount protection on v2: earlier 30d price 300_000 blocks fake 450_000 -> 350_000
    sqlx::query!(
        "INSERT INTO variant_price_history (variant_id, price_paise, recorded_at) VALUES ($1, 300000, now() - interval '5 days')",
        v2.variant.id
    )
    .execute(pool)
    .await
    .unwrap();
    let _ = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/variants/{}", v2.variant.id),
        Some(&staff_tok),
        Some(json!({ "price_paise": 450_000, "mrp_paise": 480_000 })),
    )
    .await;
    let (st, v2_upd_val) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/variants/{}", v2.variant.id),
        Some(&staff_tok),
        Some(json!({ "price_paise": 350_000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let v2_upd: AdminVariantResponse = serde_json::from_value(v2_upd_val).unwrap();
    assert!(
        v2_upd.variant.compare_at_price_paise.is_none(),
        "lowest price in prior 30 days was 300_000 <= 350_000, so strikethrough must be suppressed"
    );

    // Populate legal disclosures and publish
    let (st, pub_val) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{pid}"),
        Some(&staff_tok),
        Some(json!({
            "status": "published",
            "generic_name": "Women Co-ord Set",
            "net_quantity": 2,
            "material": "100% Linen",
            "care_instructions": "Gentle cold hand wash",
            "country_of_origin": "India",
            "manufacturer_details": "Rabistha Atelier, Bengaluru 560001",
            "consumer_care_contact": "care@rabistha.in",
            "manufacture_month_year": "Jan 2027",
            "hsn_code": "6204"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pub_detail: AdminProductDetailResponse = serde_json::from_value(pub_val).unwrap();
    assert!(pub_detail.product.compliance.publishable);
    assert!(pub_detail.product.published_at.is_some());

    // Public detail reflects swatches, sizes, custom toggle, and compare_at price
    let (st, lookup_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let lookup: PublicProductLookupResponse = serde_json::from_value(lookup_val).unwrap();
    let p = lookup.product.unwrap();
    assert!(p.allow_custom_size);
    assert_eq!(p.colors.len(), 2);
    assert_eq!(p.variants.len(), 2);

    // Rename published slug and verify old slug returns redirect target
    let new_slug = format!("renamed-linen-coord-{suffix}");
    let (st, _) = json_request(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{pid}"),
        Some(&staff_tok),
        Some(json!({ "slug": new_slug })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, old_lookup_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let old_lookup: PublicProductLookupResponse = serde_json::from_value(old_lookup_val).unwrap();
    assert!(old_lookup.product.is_none());
    assert_eq!(
        old_lookup.redirect_to_slug.as_deref(),
        Some(new_slug.as_str())
    );

    cleanup_catalog_test(
        pool,
        &[pid],
        &[
            (cust_id, &cust_email),
            (staff_id, &staff_email),
            (admin_id, &admin_email),
        ],
    )
    .await;
}

#[tokio::test]
async fn public_filters_sorts_and_cursor_pagination_work_together() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let (app, emails) = build_test_app(pool, test_config(std::env::var("DATABASE_URL").unwrap()));

    let ((admin_id, admin_email), (staff_id, staff_email, staff_tok)) =
        provision_staff_token(pool, &app, &emails).await;
    let (_, cats_val) = json_request(&app, Method::GET, "/api/v1/categories", None, None).await;
    let cats: CategoriesListResponse = serde_json::from_value(cats_val).unwrap();
    let suits_cat = cats.categories.iter().find(|c| c.slug == "suits").unwrap();
    let dresses_cat = cats
        .categories
        .iter()
        .find(|c| c.slug == "dresses")
        .unwrap();

    let tag = Uuid::new_v4().simple().to_string();
    let mut created_ids = Vec::new();
    for (idx, (cat_id, price, color, hex)) in [
        (suits_cat.id, 420_000_i64, "Sage", "#9BA88D"),
        (dresses_cat.id, 240_000_i64, "Ivory", "#FAF8F5"),
    ]
    .into_iter()
    .enumerate()
    {
        let slug = format!("sort-item-{idx}-{tag}");
        let (_, p_val) = json_request(
            &app,
            Method::POST,
            "/api/v1/admin/products",
            Some(&staff_tok),
            Some(json!({
                "category_id": cat_id,
                "slug": slug,
                "title": format!("Garment {idx} {tag}"),
                "generic_name": "Women Apparel",
                "net_quantity": 1,
                "material": "100% Cotton",
                "care_instructions": "Hand wash cold",
                "country_of_origin": "India",
                "manufacturer_details": "Rabistha",
                "consumer_care_contact": "care@rabistha.in",
                "manufacture_month_year": "Jan 2027"
            })),
        )
        .await;
        let pid = serde_json::from_value::<AdminProductDetailResponse>(p_val)
            .unwrap()
            .product
            .id;
        created_ids.push(pid);

        let (st, _) = json_request(
            &app,
            Method::POST,
            &format!("/api/v1/admin/products/{pid}/variants"),
            Some(&staff_tok),
            Some(json!({
                "sku": format!("SORT-{idx}-{tag}"),
                "color_name": color,
                "color_hex": hex,
                "size_code": "M",
                "price_paise": price,
                "mrp_paise": price,
                "stock_qty": 2
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);

        let (st, _) = json_request(
            &app,
            Method::PATCH,
            &format!("/api/v1/admin/products/{pid}"),
            Some(&staff_tok),
            Some(json!({ "status": "published" })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }

    // Search scoped to this test run & sort=price_asc with limit=1 + cursor
    let (st, p1_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products?q={tag}&sort=price_asc&limit=1"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let p1: PublicProductsListResponse = serde_json::from_value(p1_val).unwrap();
    assert_eq!(p1.products.len(), 1);
    assert_eq!(p1.products[0].min_price_paise, 240_000);
    let cur = p1.next_cursor.unwrap();

    let (st, p2_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products?q={tag}&sort=price_asc&limit=1&cursor={cur}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let p2: PublicProductsListResponse = serde_json::from_value(p2_val).unwrap();
    assert_eq!(p2.products.len(), 1);
    assert_eq!(p2.products[0].min_price_paise, 420_000);

    // Mismatched cursor rejected with 400
    let (st, _) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products?sort=newest&cursor={cur}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Category + color filter returns exact match
    let (st, filtered_val) = json_request(
        &app,
        Method::GET,
        &format!("/api/v1/products?category=suits&color=sage&size=M&q={tag}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let filtered: PublicProductsListResponse = serde_json::from_value(filtered_val).unwrap();
    assert_eq!(filtered.products.len(), 1);
    assert_eq!(filtered.products[0].category_slug, "suits");

    cleanup_catalog_test(
        pool,
        &created_ids,
        &[(staff_id, &staff_email), (admin_id, &admin_email)],
    )
    .await;
}

#[tokio::test]
async fn catalog_constraints_enforced_by_postgres() {
    let pool_owned = open_test_pool().await;
    let pool = &pool_owned;
    let mut tx = pool.begin().await.unwrap();

    let cat_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM categories WHERE slug = 'dresses' LIMIT 1")
            .fetch_one(&mut *tx)
            .await
            .unwrap();

    let prod_id: Uuid = sqlx::query_scalar!(
        "INSERT INTO products (category_id, slug, title) VALUES ($1, $2, 'DB Check Dress') RETURNING id",
        cat_id,
        format!("db-chk-{}", Uuid::new_v4().simple())
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();

    // Ambiguous GST band (262501..=295000) rejected by DB CHECK constraint (23514)
    {
        let mut sp = sqlx::Acquire::begin(&mut *tx).await.unwrap();
        let err = sqlx::query(
            "INSERT INTO product_variants (product_id, sku, color_name, color_hex, size_code, price_paise, mrp_paise) VALUES ($1, 'CHK-AMB-1', 'Ivory', '#FAF8F5', 'S', 275000, 300000)",
        )
        .bind(prod_id)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }

    // reserved_qty > stock_qty rejected by DB CHECK constraint (23514)
    {
        let mut sp = sqlx::Acquire::begin(&mut *tx).await.unwrap();
        let err = sqlx::query(
            "INSERT INTO product_variants (product_id, sku, color_name, color_hex, size_code, price_paise, mrp_paise, stock_qty, reserved_qty) VALUES ($1, 'CHK-RES-1', 'Ivory', '#FAF8F5', 'S', 300000, 320000, 1, 2)",
        )
        .bind(prod_id)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }

    tx.rollback().await.unwrap();
}
