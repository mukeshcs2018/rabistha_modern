#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::{BTreeMap, HashMap},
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
use hmac::{Hmac, KeyInit, Mac};
use http_body_util::BodyExt;
use libvips::{VipsImage, ops};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::OnceCell;
use totp_rs::Totp;
use tower::ServiceExt;
use uuid::Uuid;

use rabistha_backend::{
    app::build_app,
    config::{AppEnv, Config, EmailMode, LogFormat, R2Mode, RazorpayMode, TurnstileMode},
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
        media::vips_proc::ensure_vips_ready,
        orders::dto::{CheckoutInitResponse, OrderResponse},
        payments::{
            dto::PaymentVerificationResponse,
            gateway::{
                CreateGatewayOrderRequest, CreateGatewayRefundRequest, GatewayOrderCreated,
                GatewayPaymentInfo, GatewayRefundCreated, GatewayRefundInfo, PaymentGateway,
                verify_hmac_sha256_hex,
            },
        },
        returns::{
            dto::{
                AdminReturnsListResponse, CustomerReturnsListResponse,
                PresignedReturnPhotoResponse, ReturnRequestResponse, ReturnSettingsResponse,
                UploadReturnPhotoResponse,
            },
            storage::{PresignedUploadSpec, PrivateMediaStorage, PrivateObjectBytes},
        },
        users::dto::AddressResponse,
    },
    run_migrations,
    state::{AppState, ensure_rustls_provider},
};

type HmacSha256 = Hmac<Sha256>;

static MIGRATED_ONCE: OnceCell<()> = OnceCell::const_new();

async fn open_test_pool() -> PgPool {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set to run PostgreSQL returns tests");

    let pool = PgPoolOptions::new()
        .max_connections(10)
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

fn test_config(database_url: String, media_root: PathBuf, private_root: PathBuf) -> Config {
    Config {
        app_env: AppEnv::Development,
        api_host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        api_port: 8080,
        database_url,
        db_max_connections: 10,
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
        media_max_upload_bytes: 15_728_640,
        media_max_pixels: 40_000_000,
        vips_block_untrusted: true,
        razorpay_mode: RazorpayMode::Razorpay,
        razorpay_key_id: Some("rzp_test_fake_key_id".to_owned()),
        razorpay_key_secret: Some("rzp_test_fake_key_secret_123456".to_owned()),
        razorpay_webhook_secret: Some("rzp_test_fake_whsec_123456".to_owned()),
        r2_mode: R2Mode::Local,
        private_media_root: private_root,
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

#[derive(Default)]
struct FakeGatewayState {
    payments: HashMap<String, GatewayPaymentInfo>,
    order_payments: HashMap<String, Vec<String>>,
    refunds: HashMap<String, Vec<GatewayRefundInfo>>,
}

struct FakeRazorpayGateway {
    key_secret: String,
    webhook_secret: String,
    inner: Mutex<FakeGatewayState>,
}

impl FakeRazorpayGateway {
    fn new() -> Self {
        Self {
            key_secret: "rzp_test_fake_key_secret_123456".to_owned(),
            webhook_secret: "rzp_test_fake_whsec_123456".to_owned(),
            inner: Mutex::new(FakeGatewayState::default()),
        }
    }

    fn set_payment(&self, info: GatewayPaymentInfo) {
        let mut g = self.inner.lock().unwrap();
        g.order_payments
            .entry(info.razorpay_order_id.clone())
            .or_default()
            .push(info.razorpay_payment_id.clone());
        g.payments.insert(info.razorpay_payment_id.clone(), info);
    }

    fn sign_checkout(&self, order_id: &str, payment_id: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(self.key_secret.as_bytes()).unwrap();
        mac.update(format!("{order_id}|{payment_id}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }
}

#[async_trait]
impl PaymentGateway for FakeRazorpayGateway {
    fn public_key_id(&self) -> Option<&str> {
        Some("rzp_test_fake_key_id")
    }

    async fn create_order(
        &self,
        _req: CreateGatewayOrderRequest,
    ) -> Result<GatewayOrderCreated, AppError> {
        Ok(GatewayOrderCreated {
            razorpay_order_id: format!("order_RET{}", &Uuid::new_v4().simple().to_string()[..12]),
        })
    }

    async fn fetch_payment(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<GatewayPaymentInfo, AppError> {
        let g = self.inner.lock().unwrap();
        g.payments
            .get(razorpay_payment_id)
            .cloned()
            .ok_or_else(|| AppError::not_found("Payment not found"))
    }

    async fn fetch_order_payments(
        &self,
        razorpay_order_id: &str,
    ) -> Result<Vec<GatewayPaymentInfo>, AppError> {
        let g = self.inner.lock().unwrap();
        let ids = g
            .order_payments
            .get(razorpay_order_id)
            .cloned()
            .unwrap_or_default();
        Ok(ids
            .into_iter()
            .filter_map(|pid| g.payments.get(&pid).cloned())
            .collect())
    }

    async fn fetch_payment_refunds(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<Vec<GatewayRefundInfo>, AppError> {
        let g = self.inner.lock().unwrap();
        Ok(g.refunds
            .get(razorpay_payment_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn create_refund(
        &self,
        req: CreateGatewayRefundRequest,
    ) -> Result<GatewayRefundCreated, AppError> {
        let mut g = self.inner.lock().unwrap();
        let refund_id = format!("rfnd_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let pid = req.razorpay_payment_id.clone();
        g.refunds.entry(pid).or_default().push(GatewayRefundInfo {
            razorpay_refund_id: refund_id.clone(),
            amount_paise: req.amount_paise,
            status: "processed".to_owned(),
            internal_refund_key: Some(req.internal_refund_key),
        });
        Ok(GatewayRefundCreated {
            razorpay_refund_id: refund_id,
            status: "processed".to_owned(),
        })
    }

    fn verify_checkout_signature(
        &self,
        razorpay_order_id: &str,
        razorpay_payment_id: &str,
        signature_hex: &str,
    ) -> Result<bool, AppError> {
        verify_hmac_sha256_hex(
            self.key_secret.as_bytes(),
            format!("{razorpay_order_id}|{razorpay_payment_id}").as_bytes(),
            signature_hex,
        )
    }

    fn verify_webhook_signature(
        &self,
        raw_body: &[u8],
        signature_hex: &str,
    ) -> Result<bool, AppError> {
        verify_hmac_sha256_hex(self.webhook_secret.as_bytes(), raw_body, signature_hex)
    }
}

#[derive(Default)]
struct FakeR2Storage {
    objects: Mutex<HashMap<String, (Vec<u8>, String)>>,
}

impl FakeR2Storage {
    fn simulate_put(&self, key: &str, bytes: Vec<u8>, content_type: &str) {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_owned(), (bytes, content_type.to_owned()));
    }
}

#[async_trait]
impl PrivateMediaStorage for FakeR2Storage {
    fn mode(&self) -> &'static str {
        "r2"
    }

    fn supports_presigned_upload(&self) -> bool {
        true
    }

    async fn create_presigned_upload(
        &self,
        key: &str,
        content_type: &str,
        content_length: u64,
        expires_secs: u64,
    ) -> Result<PresignedUploadSpec, AppError> {
        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_owned(), content_type.to_owned());
        headers.insert("Content-Length".to_owned(), content_length.to_string());
        Ok(PresignedUploadSpec {
            upload_url: format!(
                "https://fake.r2.cloudflarestorage.com/rabistha-priv/{key}?X-Amz-SignedHeaders=content-length%3Bcontent-type%3Bhost"
            ),
            required_headers: headers,
            expires_in_secs: expires_secs,
        })
    }

    async fn verify_uploaded_object(
        &self,
        key: &str,
        expected_content_type: &str,
        max_bytes: u64,
    ) -> Result<u64, AppError> {
        let objects = self.objects.lock().unwrap();
        let Some((bytes, ct)) = objects.get(key) else {
            return Err(AppError::bad_request(
                "Uploaded evidence photo could not be found in private storage.",
            ));
        };
        if ct != expected_content_type || bytes.is_empty() || (bytes.len() as u64) > max_bytes {
            return Err(AppError::bad_request("R2 uploaded metadata mismatch."));
        }
        Ok(bytes.len() as u64)
    }

    async fn put_local_object(&self, _key: &str, _bytes: &[u8]) -> Result<(), AppError> {
        Err(AppError::bad_request("Not in local mode"))
    }

    async fn read_object(
        &self,
        key: &str,
        expected_content_type: &str,
    ) -> Result<PrivateObjectBytes, AppError> {
        let objects = self.objects.lock().unwrap();
        let (bytes, _) = objects
            .get(key)
            .ok_or_else(|| AppError::not_found("Private photo not found."))?;
        Ok(PrivateObjectBytes {
            bytes: bytes.clone(),
            content_type: expected_content_type.to_owned(),
        })
    }

    fn create_signed_read_url(
        &self,
        key: &str,
        expires_secs: u64,
    ) -> Result<Option<String>, AppError> {
        Ok(Some(format!(
            "https://fake.r2.cloudflarestorage.com/rabistha-priv/{key}?X-Amz-Expires={expires_secs}"
        )))
    }
}

fn synthetic_png_bytes() -> Vec<u8> {
    ensure_vips_ready().unwrap();
    let base = ops::black(20, 20).unwrap();
    let colored = VipsImage::new_from_image(&base, &[210.0, 165.0, 145.0, 255.0]).unwrap();
    ops::pngsave_buffer(&colored).unwrap()
}

fn multipart_return_body(boundary: &str, order_id: Uuid, file_bytes: &[u8], ct: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"order_id\"\r\n\r\n{order_id}\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"evidence.png\"\r\nContent-Type: {ct}\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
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
    origin: Option<&str>,
    body: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(header::COOKIE, c);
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

async fn login_admin_cookie(app: &Router, pool: &PgPool, cfg: &Config) -> String {
    let email = format!("ret-admin-{}@rabistha.test", Uuid::new_v4().simple());
    let pw = "ReturnAdminPass#2027";
    let pw_svc = PasswordService::new(1);
    let totp_svc = TotpService::new(cfg.totp_encryption_key);
    let prov =
        create_or_promote_admin(pool, &pw_svc, &totp_svc, &email, "Returns Admin", pw.into())
            .await
            .unwrap();
    let code = Totp::from_url(&prov.otpauth_url)
        .unwrap()
        .generate_current()
        .to_string();

    let res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": pw,
            "totp_code": code,
            "turnstile_token": "ok",
            "client_type": "web"
        })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    extract_cookie_pair(res.headers(), "rabistha_session").unwrap()
}

async fn signup_customer_with_address(
    app: &Router,
    email_sender: &MemoryEmailSender,
) -> (String, Uuid) {
    let email = format!("ret-cust-{}@rabistha.test", Uuid::new_v4().simple());
    let pw = "CustomerPass#2027";
    let _ = email_sender.drain();

    let otp_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/otp/request",
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({ "email": email, "purpose": "signup", "turnstile_token": "ok" })),
    )
    .await;
    assert_eq!(otp_res.status(), StatusCode::ACCEPTED);
    let otp = email_sender
        .drain()
        .pop()
        .unwrap()
        .text_body
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| s.len() == 6)
        .unwrap()
        .to_owned();

    let s_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": pw,
            "full_name": "Meera Nair",
            "otp_code": otp,
            "turnstile_token": "ok",
            "client_type": "web"
        })),
    )
    .await;
    assert_eq!(s_res.status(), StatusCode::CREATED);
    let cookie = extract_cookie_pair(s_res.headers(), "rabistha_session").unwrap();

    let addr_res = send_json(
        app,
        Method::POST,
        "/api/v1/addresses",
        Some(&cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "label": "Home",
            "recipient_name": "Meera Nair",
            "phone": "9876543210",
            "line1": "12 Panchsheel Marg",
            "city": "Jaipur",
            "state": "Rajasthan",
            "pincode": "302001",
            "is_default": true
        })),
    )
    .await;
    assert_eq!(addr_res.status(), StatusCode::CREATED);
    let addr: AddressResponse = read_json(addr_res).await;
    (cookie, addr.address.id)
}

async fn seed_delivered_mixed_order(
    app: &Router,
    gw: &FakeRazorpayGateway,
    admin_cookie: &str,
    cust_cookie: &str,
    address_id: Uuid,
) -> (Uuid, Uuid, Uuid, Uuid) {
    let cats: CategoriesListResponse =
        read_json(send_json(app, Method::GET, "/api/v1/categories", None, None, None).await).await;
    let cat_id = cats.categories[0].id;

    // 1. Ready-size product
    let prod_ready: AdminProductDetailResponse = read_json(
        send_json(
            app,
            Method::POST,
            "/api/v1/admin/products",
            Some(admin_cookie),
            Some("http://127.0.0.1:3000"),
            Some(json!({
                "category_id": cat_id,
                "slug": format!("ret-ready-{}", Uuid::new_v4().simple()),
                "title": "Silk Embroidered Co-ord",
                "allow_custom_size": true,
                "generic_name": "Co-ord Set",
                "net_quantity": 2,
                "material": "Handloom Silk",
                "care_instructions": "Dry clean",
                "country_of_origin": "India",
                "manufacturer_details": "Rabistha Atelier Jaipur",
                "consumer_care_contact": "care@rabistha.in",
                "manufacture_month_year": "Jan 2027"
            })),
        )
        .await,
    )
    .await;
    let var_ready: AdminVariantResponse = read_json(
        send_json(
            app,
            Method::POST,
            &format!("/api/v1/admin/products/{}/variants", prod_ready.product.id),
            Some(admin_cookie),
            Some("http://127.0.0.1:3000"),
            Some(json!({
                "sku": format!("RET-RDY-{}", &Uuid::new_v4().simple().to_string()[..8]),
                "color_name": "Ivory",
                "color_hex": "#FAF8F5",
                "size_code": "M",
                "price_paise": 200_000,
                "mrp_paise": 240_000,
                "stock_qty": 4,
                "weight_grams": 400,
                "is_active": true
            })),
        )
        .await,
    )
    .await;
    let _ = send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{}", prod_ready.product.id),
        Some(admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "status": "published" })),
    )
    .await;

    // Add 2 ready-size units + 1 custom-tailored unit to bag
    let add1 = send_json(
        app,
        Method::POST,
        "/api/v1/cart/items",
        Some(cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": var_ready.variant.id, "quantity": 2 })),
    )
    .await;
    assert_eq!(add1.status(), StatusCode::OK);

    let add2 = send_json(
        app,
        Method::POST,
        "/api/v1/cart/items",
        Some(cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "variant_id": var_ready.variant.id,
            "quantity": 1,
            "is_custom_size": true,
            "measurements": {
                "bust_in": 36.0,
                "waist_in": 30.0,
                "hip_in": 39.0,
                "shoulder_in": 14.5,
                "sleeve_length_in": 17.0,
                "top_length_in": 26.0,
                "bottom_length_in": 38.0
            }
        })),
    )
    .await;
    assert_eq!(add2.status(), StatusCode::OK);

    let init: CheckoutInitResponse = read_json(
        send_json(
            app,
            Method::POST,
            "/api/v1/checkout",
            Some(cust_cookie),
            Some("http://127.0.0.1:3000"),
            Some(
                json!({ "address_id": address_id, "idempotency_key": Uuid::new_v4().to_string() }),
            ),
        )
        .await,
    )
    .await;

    let pay_id = format!("pay_RET_{}", &Uuid::new_v4().simple().to_string()[..8]);
    gw.set_payment(GatewayPaymentInfo {
        razorpay_payment_id: pay_id.clone(),
        razorpay_order_id: init.razorpay.razorpay_order_id.clone(),
        amount_paise: init.order.grand_total_paise,
        currency: "INR".to_owned(),
        status: "captured".to_owned(),
        method: "upi".to_owned(),
        error_description: None,
    });
    let sig = gw.sign_checkout(&init.razorpay.razorpay_order_id, &pay_id);
    let ver = send_json(
        app,
        Method::POST,
        "/api/v1/checkout/verify",
        Some(cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "order_id": init.order.id,
            "razorpay_order_id": init.razorpay.razorpay_order_id,
            "razorpay_payment_id": pay_id,
            "razorpay_signature": sig
        })),
    )
    .await;
    assert_eq!(ver.status(), StatusCode::OK);
    let ver_body: PaymentVerificationResponse = read_json(ver).await;
    assert_eq!(ver_body.order_status, "paid");

    let ready_oi_id = init
        .order
        .items
        .iter()
        .find(|i| !i.is_custom_size)
        .unwrap()
        .id;
    let custom_oi_id = init
        .order
        .items
        .iter()
        .find(|i| i.is_custom_size)
        .unwrap()
        .id;
    (
        init.order.id,
        var_ready.variant.id,
        ready_oi_id,
        custom_oi_id,
    )
}

async fn mark_order_delivered(app: &Router, admin_cookie: &str, order_id: Uuid) {
    let s1 = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/orders/{order_id}/status"),
        Some(admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "target_status": "shipped",
            "tracking_carrier": "BlueDart",
            "tracking_number": "BD987654321",
            "tracking_url": "https://track.bluedart.example/BD987654321"
        })),
    )
    .await;
    assert_eq!(s1.status(), StatusCode::OK);

    let s2 = send_json(
        app,
        Method::POST,
        &format!("/api/v1/admin/orders/{order_id}/status"),
        Some(admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "target_status": "delivered" })),
    )
    .await;
    assert_eq!(s2.status(), StatusCode::OK);
}

#[tokio::test]
async fn return_eligibility_3_day_window_defective_torn_only_and_private_photo_security() {
    let pool = open_test_pool().await;
    let media_dir = std::env::temp_dir().join(format!("rabistha-ret-pub-{}", Uuid::new_v4()));
    let priv_dir = std::env::temp_dir().join(format!("rabistha-ret-priv-{}", Uuid::new_v4()));
    let cfg = test_config(
        std::env::var("DATABASE_URL").unwrap(),
        media_dir.clone(),
        priv_dir.clone(),
    );
    ensure_rustls_provider();
    let gw = Arc::new(FakeRazorpayGateway::new());
    let email = Arc::new(MemoryEmailSender::default());
    let state = AppState::with_overrides(
        pool.clone(),
        cfg.clone(),
        Arc::new(AcceptAllTurnstile),
        email.clone(),
    )
    .with_payment_gateway(gw.clone());
    let app = build_app(state);

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (cust_cookie, addr_id) = signup_customer_with_address(&app, &email).await;
    let (other_cookie, _) = signup_customer_with_address(&app, &email).await;

    let (order_id, _vid, ready_oi_id, _custom_oi_id) =
        seed_delivered_mixed_order(&app, &gw, &admin_cookie, &cust_cookie, addr_id).await;

    // Seeded default return window is 3 days per owner decision
    let settings_res = send_json(
        &app,
        Method::GET,
        "/api/v1/returns/settings",
        None,
        None,
        None,
    )
    .await;
    assert_eq!(settings_res.status(), StatusCode::OK);
    let settings_body: ReturnSettingsResponse = read_json(settings_res).await;
    assert_eq!(settings_body.settings.return_window_days, 3);
    assert_eq!(settings_body.settings.max_photos_per_return, 5);

    // Cannot request return while order is still paid (before delivery)
    let before_deliv = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "torn",
            "customer_note": "Sleeve torn at seam",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [Uuid::new_v4()]
        })),
    )
    .await;
    assert_eq!(before_deliv.status(), StatusCode::CONFLICT);

    mark_order_delivered(&app, &admin_cookie, order_id).await;

    // Reject SVG upload cleanly
    let boundary = "----RabisthaRetBoundary";
    let svg_body = multipart_return_body(
        boundary,
        order_id,
        b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
        "image/svg+xml",
    );
    let bad_upload = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/returns/photos")
                .header(header::COOKIE, &cust_cookie)
                .header(header::ORIGIN, "http://127.0.0.1:3000")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(svg_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_upload.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Valid PNG upload sanitizes to private WebP directory (never exposed under public /media/products)
    let png_bytes = synthetic_png_bytes();
    let ok_body = multipart_return_body(boundary, order_id, &png_bytes, "image/png");
    let ok_upload = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/returns/photos")
                .header(header::COOKIE, &cust_cookie)
                .header(header::ORIGIN, "http://127.0.0.1:3000")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(ok_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_upload.status(), StatusCode::CREATED);
    let photo: UploadReturnPhotoResponse = read_json(ok_upload).await;
    assert_eq!(photo.content_type, "image/webp");
    assert!(
        !media_dir.exists()
            || std::fs::read_dir(&media_dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(true)
    );

    // Reject non-defective reasons ("changed_mind") and missing photos
    let bad_reason = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "changed_mind",
            "customer_note": "Did not like colour",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [photo.photo_id]
        })),
    )
    .await;
    assert_eq!(bad_reason.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Simulate expired return window (4 days after delivery > 3 day limit)
    sqlx::query!(
        "UPDATE orders SET delivered_at = now() - interval '4 days' WHERE id = $1",
        order_id
    )
    .execute(&pool)
    .await
    .unwrap();

    let expired_ret = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "defective",
            "customer_note": "Embroidery torn on sleeve",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [photo.photo_id]
        })),
    )
    .await;
    assert_eq!(expired_ret.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Restore delivered_at inside 3-day window and submit cleanly
    sqlx::query!(
        "UPDATE orders SET delivered_at = now() - interval '1 day' WHERE id = $1",
        order_id
    )
    .execute(&pool)
    .await
    .unwrap();
    let _ = email.drain();

    let create_ret = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "torn",
            "customer_note": "Embroidery hem torn on left side",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [photo.photo_id]
        })),
    )
    .await;
    assert_eq!(create_ret.status(), StatusCode::CREATED);
    let ret: ReturnRequestResponse = read_json(create_ret).await;
    assert_eq!(ret.return_request.status, "requested");
    assert_eq!(ret.return_request.photos.len(), 1);
    assert!(
        email
            .drain()
            .iter()
            .any(|m| m.subject.contains("Return Request Received"))
    );

    // Private photo endpoint works for owner, and returns 404 (not leaked) for another customer
    let photo_uri = &ret.return_request.photos[0].view_path;
    let owner_photo = send_json(&app, Method::GET, photo_uri, Some(&cust_cookie), None, None).await;
    assert_eq!(owner_photo.status(), StatusCode::OK);
    let other_photo = send_json(
        &app,
        Method::GET,
        photo_uri,
        Some(&other_cookie),
        None,
        None,
    )
    .await;
    assert_eq!(other_photo.status(), StatusCode::NOT_FOUND);

    let cust_list: CustomerReturnsListResponse = read_json(
        send_json(
            &app,
            Method::GET,
            "/api/v1/returns",
            Some(&cust_cookie),
            None,
            None,
        )
        .await,
    )
    .await;
    assert!(
        cust_list
            .items
            .iter()
            .any(|r| r.id == ret.return_request.id)
    );

    let _ = std::fs::remove_dir_all(&media_dir);
    let _ = std::fs::remove_dir_all(&priv_dir);
}

#[tokio::test]
async fn admin_return_moderation_approve_restock_refund_credit_note_reject_and_custom_size_guard() {
    let pool = open_test_pool().await;
    let media_dir = std::env::temp_dir().join(format!("rabistha-ret2-pub-{}", Uuid::new_v4()));
    let priv_dir = std::env::temp_dir().join(format!("rabistha-ret2-priv-{}", Uuid::new_v4()));
    let cfg = test_config(
        std::env::var("DATABASE_URL").unwrap(),
        media_dir.clone(),
        priv_dir.clone(),
    );
    ensure_rustls_provider();
    let gw = Arc::new(FakeRazorpayGateway::new());
    let email = Arc::new(MemoryEmailSender::default());
    let state = AppState::with_overrides(
        pool.clone(),
        cfg.clone(),
        Arc::new(AcceptAllTurnstile),
        email.clone(),
    )
    .with_payment_gateway(gw.clone());
    let app = build_app(state);

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (cust_cookie, addr_id) = signup_customer_with_address(&app, &email).await;
    let (order_id, vid_ready, ready_oi_id, custom_oi_id) =
        seed_delivered_mixed_order(&app, &gw, &admin_cookie, &cust_cookie, addr_id).await;
    mark_order_delivered(&app, &admin_cookie, order_id).await;

    // Upload 2 photos (one for return 1: 1 ready + 1 custom; one for return 2: remaining 1 ready)
    let boundary = "----RabisthaModBoundary";
    let png_bytes = synthetic_png_bytes();
    let p1: UploadReturnPhotoResponse = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/returns/photos")
                    .header(header::COOKIE, &cust_cookie)
                    .header(header::ORIGIN, "http://127.0.0.1:3000")
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(multipart_return_body(
                        boundary,
                        order_id,
                        &png_bytes,
                        "image/png",
                    )))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let ret1: ReturnRequestResponse = read_json(
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/orders/{order_id}/returns"),
            Some(&cust_cookie),
            Some("http://127.0.0.1:3000"),
            Some(json!({
                "reason_category": "defective",
                "customer_note": "1 ready piece & custom piece defective stitching",
                "items": [
                    { "order_item_id": ready_oi_id, "quantity": 1 },
                    { "order_item_id": custom_oi_id, "quantity": 1 }
                ],
                "photo_ids": [p1.photo_id]
            })),
        )
        .await,
    )
    .await;

    // Customer RBAC blocked from admin return endpoints
    let forb = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/returns",
        Some(&cust_cookie),
        None,
        None,
    )
    .await;
    assert_eq!(forb.status(), StatusCode::FORBIDDEN);

    let adm_list: AdminReturnsListResponse = read_json(
        send_json(
            &app,
            Method::GET,
            &format!(
                "/api/v1/admin/returns?q={}",
                ret1.return_request.return_number
            ),
            Some(&admin_cookie),
            None,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(adm_list.items.len(), 1);

    // Passing custom-tailored item inside restock_item_ids is rejected (422)
    let bad_restock = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/admin/returns/{}/approve", ret1.return_request.id),
        Some(&admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason": "Inspecting defect",
            "restock_item_ids": [custom_oi_id],
            "shipping_refund_paise": 0
        })),
    )
    .await;
    assert_eq!(bad_restock.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Approve ret1 with ready_oi_id restocked (stock rises 2 -> 3), Razorpay refund + FY Credit Note!
    let _ = email.drain();
    let app_res = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/admin/returns/{}/approve", ret1.return_request.id),
        Some(&admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason": "Verified seam defect; restock ready item and refund",
            "restock_item_ids": [ready_oi_id],
            "shipping_refund_paise": 0
        })),
    )
    .await;
    assert_eq!(app_res.status(), StatusCode::OK);
    let approved: ReturnRequestResponse = read_json(app_res).await;
    assert_eq!(approved.return_request.status, "completed");
    assert!(approved.return_request.refund_id.is_some());
    assert!(approved.return_request.credit_note_number.is_some());
    let cn_num = approved.return_request.credit_note_number.unwrap();
    assert!(cn_num.len() <= 16);

    let mails = email.drain();
    assert!(mails.iter().any(|m| m.subject.contains("Return Approved")));

    // Stock of vid_ready rose from 2 -> 3 cleanly (and custom item did NOT increment ready stock!)
    let stock_after = sqlx::query_scalar!(
        "SELECT stock_qty FROM product_variants WHERE id = $1",
        vid_ready
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_after, 3);

    // Reject flow on remaining 1 unit of ready_oi_id
    let p2: UploadReturnPhotoResponse = read_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/returns/photos")
                    .header(header::COOKIE, &cust_cookie)
                    .header(header::ORIGIN, "http://127.0.0.1:3000")
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(multipart_return_body(
                        boundary,
                        order_id,
                        &png_bytes,
                        "image/png",
                    )))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let ret2: ReturnRequestResponse = read_json(
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/orders/{order_id}/returns"),
            Some(&cust_cookie),
            Some("http://127.0.0.1:3000"),
            Some(json!({
                "reason_category": "torn",
                "customer_note": "Duplicate claim photo test",
                "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
                "photo_ids": [p2.photo_id]
            })),
        )
        .await,
    )
    .await;

    let _ = email.drain();
    let rej_res = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/admin/returns/{}/reject", ret2.return_request.id),
        Some(&admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "reason": "Photo shows intentional cut outside defect policy" })),
    )
    .await;
    assert_eq!(rej_res.status(), StatusCode::OK);
    let rejected: ReturnRequestResponse = read_json(rej_res).await;
    assert_eq!(rejected.return_request.status, "rejected");
    assert!(
        email
            .drain()
            .iter()
            .any(|m| m.subject.contains("Return Request Update"))
    );

    // Check OrderDetailDto exposes credit note and active/eligible flags
    let ord_det: OrderResponse = read_json(
        send_json(
            &app,
            Method::GET,
            &format!("/api/v1/orders/{order_id}"),
            Some(&cust_cookie),
            None,
            None,
        )
        .await,
    )
    .await;
    assert!(ord_det.order.return_eligible_now);
    assert_eq!(ord_det.order.returns.len(), 2);

    let _ = std::fs::remove_dir_all(&media_dir);
    let _ = std::fs::remove_dir_all(&priv_dir);
}

#[tokio::test]
async fn r2_presigned_upload_and_verification_flow() {
    let pool = open_test_pool().await;
    let media_dir = std::env::temp_dir().join(format!("rabistha-ret-r2-pub-{}", Uuid::new_v4()));
    let priv_dir = std::env::temp_dir().join(format!("rabistha-ret-r2-priv-{}", Uuid::new_v4()));
    let cfg = test_config(
        std::env::var("DATABASE_URL").unwrap(),
        media_dir.clone(),
        priv_dir.clone(),
    );
    ensure_rustls_provider();
    let gw = Arc::new(FakeRazorpayGateway::new());
    let email = Arc::new(MemoryEmailSender::default());
    let fake_r2 = Arc::new(FakeR2Storage::default());
    let state = AppState::with_overrides(
        pool.clone(),
        cfg.clone(),
        Arc::new(AcceptAllTurnstile),
        email.clone(),
    )
    .with_payment_gateway(gw.clone())
    .with_private_storage(fake_r2.clone());
    let app = build_app(state);

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let (cust_cookie, addr_id) = signup_customer_with_address(&app, &email).await;
    let (order_id, _vid, ready_oi_id, _custom_oi_id) =
        seed_delivered_mixed_order(&app, &gw, &admin_cookie, &cust_cookie, addr_id).await;
    mark_order_delivered(&app, &admin_cookie, order_id).await;

    let png_bytes = synthetic_png_bytes();
    let presign_res = send_json(
        &app,
        Method::POST,
        "/api/v1/returns/photos/presign",
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "order_id": order_id,
            "content_type": "image/png",
            "byte_size": png_bytes.len()
        })),
    )
    .await;
    assert_eq!(presign_res.status(), StatusCode::CREATED);
    let presigned: PresignedReturnPhotoResponse = read_json(presign_res).await;
    assert!(
        presigned
            .upload_url
            .contains("X-Amz-SignedHeaders=content-length%3Bcontent-type%3Bhost")
    );
    assert_eq!(
        presigned.required_headers.get("Content-Type").unwrap(),
        "image/png"
    );

    // Submitting return before R2 object actually exists fails cleanly (400)
    let missing_obj = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "defective",
            "customer_note": "Button missing on placket",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [presigned.photo_id]
        })),
    )
    .await;
    assert_eq!(missing_obj.status(), StatusCode::BAD_REQUEST);

    // Simulate client PUT to presigned R2 URL using storage_key from DB
    let storage_key = sqlx::query_scalar!(
        "SELECT storage_key FROM return_photos WHERE id = $1",
        presigned.photo_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    fake_r2.simulate_put(&storage_key, png_bytes.clone(), "image/png");

    let ok_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/returns"),
        Some(&cust_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "reason_category": "defective",
            "customer_note": "Button missing on front placket",
            "items": [{ "order_item_id": ready_oi_id, "quantity": 1 }],
            "photo_ids": [presigned.photo_id]
        })),
    )
    .await;
    assert_eq!(ok_create.status(), StatusCode::CREATED);
    let ret: ReturnRequestResponse = read_json(ok_create).await;
    assert!(ret.return_request.photos[0].signed_url.is_some());

    let stream = send_json(
        &app,
        Method::GET,
        &ret.return_request.photos[0].view_path,
        Some(&cust_cookie),
        None,
        None,
    )
    .await;
    assert_eq!(stream.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(&media_dir);
    let _ = std::fs::remove_dir_all(&priv_dir);
}
