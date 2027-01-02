#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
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
use libvips::{VipsImage, ops};
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::OnceCell;
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::{build_app, openapi_spec},
    config::{AppEnv, Config, EmailMode, LogFormat, RazorpayMode, TurnstileMode},
    error::{AppError, ErrorEnvelope},
    jobs::run_background_workers,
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
            AdminProductDetailResponse, PublicProductLookupResponse, PublicProductsListResponse,
        },
        media::{
            dto::{MediaStatusDto, ProductMediaListResponse, ProductMediaResponse},
            vips_proc::{ensure_vips_ready, staging_file_path},
        },
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL media tests");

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

fn test_config(database_url: String, media_root: PathBuf, max_upload_bytes: usize) -> Config {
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
        media_root,
        media_max_upload_bytes: max_upload_bytes,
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
    async fn verify(&self, _token: &str, _remote_ip: Option<IpAddr>) -> Result<(), AppError> {
        Ok(())
    }
}

fn build_test_app(
    pool: PgPool,
    media_root: PathBuf,
    max_upload_bytes: usize,
) -> (AppState, Router) {
    ensure_rustls_provider();
    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let config = test_config(db_url, media_root, max_upload_bytes);
    let state = AppState::with_overrides(
        pool,
        config,
        Arc::new(AcceptAllTurnstile),
        Arc::new(MemoryEmailSender::default()),
    );
    let router = build_app(state.clone());
    (state, router)
}

async fn login_admin_bearer(
    app: &Router,
    pool: &PgPool,
    email: &str,
    password: &str,
) -> (Uuid, String) {
    let passwords = PasswordService::new(2);
    let totp_svc = TotpService::new([0x42_u8; 32]);
    let provisioned = create_or_promote_admin(
        pool,
        &passwords,
        &totp_svc,
        email,
        "Media Admin",
        password.to_owned(),
    )
    .await
    .unwrap();

    let totp = Totp::from_url(&provisioned.otpauth_url).unwrap();
    let totp_code = totp.generate_current().to_string();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": email,
                        "password": password,
                        "totp_code": totp_code,
                        "turnstile_token": "ok",
                        "client_type": "mobile"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let auth: AuthResponse = serde_json::from_slice(&body_bytes).unwrap();
    (provisioned.user_id, auth.session_token.unwrap())
}

fn multipart_body(
    boundary: &str,
    fields: &[(&str, &str)],
    file_name: &str,
    content_type: &str,
    file_bytes: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, val) in fields {
        out.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

fn synthetic_png_bytes(width: i32, height: i32) -> Vec<u8> {
    ensure_vips_ready().unwrap();
    let base = ops::black(width, height).unwrap();
    let colored = VipsImage::new_from_image(&base, &[220.0, 175.0, 150.0, 255.0]).unwrap();
    ops::pngsave_buffer(&colored).unwrap()
}

#[test]
fn openapi_spec_exposes_media_endpoints() {
    let spec = openapi_spec();
    let json = serde_json::to_value(spec).unwrap();
    let paths = json.get("paths").and_then(|v| v.as_object()).unwrap();
    assert!(paths.contains_key("/api/v1/admin/products/{id}/media"));
    assert!(paths.contains_key("/api/v1/admin/products/{id}/media/reorder"));
    assert!(paths.contains_key("/api/v1/admin/media/{media_id}"));
}

#[tokio::test]
async fn upload_rejects_svg_or_oversized_files() {
    let pool = open_test_pool().await;
    let media_dir = std::env::temp_dir().join(format!("rabistha-media-reject-{}", Uuid::new_v4()));
    let (_state, app) = build_test_app(pool.clone(), media_dir.clone(), 1_000);

    let admin_email = format!("media-reject-{}@rabistha.test", Uuid::new_v4());
    let (admin_id, token) = login_admin_bearer(&app, &pool, &admin_email, "StrongPass#2027").await;

    let cat_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM categories WHERE slug = 'suits' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let slug = format!("media-reject-{}", Uuid::new_v4().simple());
    let prod_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/admin/products")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "category_id": cat_id,
                        "slug": slug,
                        "title": "Media Reject Test Suit"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_body: AdminProductDetailResponse =
        serde_json::from_slice(&prod_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let prod_id = prod_body.product.id;

    // 1. SVG disguised with image/jpeg Content-Type must be rejected cleanly with 422.
    let boundary = "rabisthaboundary123";
    let svg_body = multipart_body(
        boundary,
        &[("alt_text", "Disguised SVG")],
        "photo.jpg",
        "image/jpeg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
    );
    let svg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/admin/products/{prod_id}/media"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(svg_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(svg_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 2. Oversized multipart body (> 1000 bytes limit) must return standard 413 JSON error.
    let big_body = multipart_body(
        boundary,
        &[],
        "huge.jpg",
        "image/jpeg",
        &vec![0xFF_u8; 2048],
    );
    let big_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/admin/products/{prod_id}/media"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(big_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(big_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let env: ErrorEnvelope =
        serde_json::from_slice(&big_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(env.error.code, "PAYLOAD_TOO_LARGE");

    sqlx::query!("DELETE FROM products WHERE id = $1", prod_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("DELETE FROM users WHERE id = $1", admin_id)
        .execute(&pool)
        .await
        .unwrap();
    let _ = fs::remove_dir_all(&media_dir);
}

#[tokio::test]
async fn upload_processes_via_apalis_worker_to_webp_and_serves_storefront() {
    let pool = open_test_pool().await;
    let media_dir = std::env::temp_dir().join(format!("rabistha-media-e2e-{}", Uuid::new_v4()));
    let (state, app) = build_test_app(pool.clone(), media_dir.clone(), 15_728_640);

    let admin_email = format!("media-e2e-{}@rabistha.test", Uuid::new_v4());
    let (admin_id, token) = login_admin_bearer(&app, &pool, &admin_email, "StrongPass#2027").await;

    let cat_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM categories WHERE slug = 'co-ord-sets' LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let slug = format!("media-e2e-{}", Uuid::new_v4().simple());

    let create_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/admin/products")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "category_id": cat_id,
                        "slug": slug,
                        "title": "Media Gallery Co-ord",
                        "subtitle": "Pure linen set",
                        "fabric": "100% Linen",
                        "is_featured": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created: AdminProductDetailResponse =
        serde_json::from_slice(&create_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    let prod_id = created.product.id;

    // Add variant + complete disclosures so product can publish.
    let var_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/admin/products/{prod_id}/variants"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "sku": format!("RBS-MED-{}", Uuid::new_v4().simple()),
                        "color_name": "Ivory",
                        "color_hex": "#FAF8F5",
                        "size_code": "M",
                        "price_paise": 390000,
                        "mrp_paise": 420000,
                        "stock_qty": 6
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(var_resp.status(), StatusCode::CREATED);

    let pub_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/admin/products/{prod_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "status": "published",
                        "generic_name": "Women Co-ord Set",
                        "net_quantity": 2,
                        "material": "100% Linen",
                        "care_instructions": "Gentle cold wash",
                        "country_of_origin": "India",
                        "manufacturer_details": "Rabistha Atelier, Jaipur",
                        "consumer_care_contact": "care@rabistha.in",
                        "manufacture_month_year": "Jan 2027"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pub_resp.status(), StatusCode::OK);

    // Start real Apalis Postgres worker concurrently.
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let worker_task = tokio::spawn(run_background_workers(state.clone(), shutdown_rx));

    // Upload real PNG image via multipart.
    let png = synthetic_png_bytes(1600, 2000);
    let boundary = "rabisthamediaup01";
    let body_bytes = multipart_body(
        boundary,
        &[
            ("color_name", "Ivory"),
            ("alt_text", "Ivory linen kurta and trouser front view"),
            ("is_primary", "true"),
            ("sort_order", "0"),
        ],
        "garment.png",
        "image/png",
        &png,
    );

    let up_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/admin/products/{prod_id}/media"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body_bytes))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(up_resp.status(), StatusCode::ACCEPTED);
    let up_dto: ProductMediaResponse =
        serde_json::from_slice(&up_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let media_id = up_dto.media.id;
    assert_eq!(up_dto.media.status, MediaStatusDto::Processing);

    // Poll DB until the real Apalis worker completes the WebP & OG JPEG encoding.
    let mut ready_detail: Option<AdminProductDetailResponse> = None;
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let check = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/api/v1/admin/products/{prod_id}"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: AdminProductDetailResponse =
            serde_json::from_slice(&check.into_body().collect().await.unwrap().to_bytes()).unwrap();
        if detail
            .product
            .media
            .first()
            .is_some_and(|m| m.status == MediaStatusDto::Ready)
        {
            ready_detail = Some(detail);
            break;
        }
    }
    let _ = shutdown_tx.send(());
    let _ = worker_task.await;

    let ready_detail = ready_detail.expect("Apalis worker must process uploaded image to ready");
    let item = &ready_detail.product.media[0];
    assert_eq!(item.width, Some(1400));
    assert_eq!(item.height, Some(1750));
    assert!(item.lg_bytes.unwrap() <= 307_200);
    assert!(!staging_file_path(&media_dir, media_id).exists());

    let lg_url = item.lg_url.as_ref().unwrap();
    let og_url = item.og_url.as_ref().unwrap();

    // Serve derivative directly via /media/products/* route with immutable cache header.
    let serve_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(lg_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(serve_resp.status(), StatusCode::OK);
    assert_eq!(
        serve_resp.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );
    let served_bytes = serve_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&served_bytes[0..4], b"RIFF");
    assert_eq!(&served_bytes[8..12], b"WEBP");

    let og_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(og_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(og_resp.status(), StatusCode::OK);
    let og_bytes = og_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&og_bytes[0..3], &[0xFF, 0xD8, 0xFF]);

    // Storefront list + product detail endpoints expose ready images cleanly.
    let pub_list_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/products?featured=true&limit=24")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pub_list_resp.status(), StatusCode::OK);
    let pub_list: PublicProductsListResponse = serde_json::from_slice(
        &pub_list_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap();
    let found = pub_list.products.iter().find(|p| p.id == prod_id).unwrap();
    assert_eq!(found.primary_image.as_ref().unwrap().id, media_id);

    let pdp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/v1/products/{slug}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let pdp: PublicProductLookupResponse =
        serde_json::from_slice(&pdp_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(pdp.product.unwrap().media.len(), 1);

    // Update alt text & reorder endpoint cleanly.
    let patch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/admin/media/{media_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "alt_text": "Updated ivory linen drape", "color_name": "" })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let patched: ProductMediaResponse =
        serde_json::from_slice(&patch_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(patched.media.alt_text, "Updated ivory linen drape");
    assert_eq!(patched.media.color_name, None);

    let reorder_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/admin/products/{prod_id}/media/reorder"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "ordered_ids": [media_id] }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reorder_resp.status(), StatusCode::OK);
    let reordered: ProductMediaListResponse =
        serde_json::from_slice(&reorder_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(reordered.media.len(), 1);

    // Delete media removes row and deletes derivatives from disk.
    let del_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/admin/media/{media_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::OK);

    tokio::time::sleep(Duration::from_millis(50)).await;
    let missing_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(lg_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);

    sqlx::query!("DELETE FROM products WHERE id = $1", prod_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("DELETE FROM users WHERE id = $1", admin_id)
        .execute(&pool)
        .await
        .unwrap();
    let _ = fs::remove_dir_all(&media_dir);
}
