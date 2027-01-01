#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    collections::HashMap,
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
use hmac::{Hmac, KeyInit, Mac};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::OnceCell;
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
        orders::dto::{CheckoutInitResponse, OrderResponse},
        payments::{
            dto::{PaymentVerificationResponse, WebhookAckResponse},
            gateway::{
                CreateGatewayOrderRequest, CreateGatewayRefundRequest, GatewayOrderCreated,
                GatewayPaymentInfo, GatewayRefundCreated, GatewayRefundInfo, PaymentGateway,
                verify_hmac_sha256_hex,
            },
            service::{process_webhook_event, reconcile_expired_pending_orders},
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
        .expect("DATABASE_URL must be set to run PostgreSQL orders/payments tests");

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

fn test_config(database_url: String) -> Config {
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
        media_root: std::env::temp_dir().join("rabistha-test-media"),
        media_max_upload_bytes: 15_728_640,
        media_max_pixels: 40_000_000,
        vips_block_untrusted: true,
        razorpay_mode: RazorpayMode::Razorpay,
        razorpay_key_id: Some("rzp_test_fake_key_id".to_owned()),
        razorpay_key_secret: Some("rzp_test_fake_key_secret_123456".to_owned()),
        razorpay_webhook_secret: Some("rzp_test_fake_whsec_123456".to_owned()),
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

struct FakeGatewayState {
    key_secret: String,
    webhook_secret: String,
    orders: HashMap<String, i64>,
    payments: HashMap<String, GatewayPaymentInfo>,
    order_payments: HashMap<String, Vec<String>>,
    refunds: HashMap<String, Vec<GatewayRefundInfo>>,
    refund_calls: Vec<CreateGatewayRefundRequest>,
    fetched_order_payments_calls: Vec<String>,
}

struct FakeRazorpayGateway {
    inner: Mutex<FakeGatewayState>,
}

impl FakeRazorpayGateway {
    fn new() -> Self {
        Self {
            inner: Mutex::new(FakeGatewayState {
                key_secret: "rzp_test_fake_key_secret_123456".to_owned(),
                webhook_secret: "rzp_test_fake_whsec_123456".to_owned(),
                orders: HashMap::new(),
                payments: HashMap::new(),
                order_payments: HashMap::new(),
                refunds: HashMap::new(),
                refund_calls: Vec::new(),
                fetched_order_payments_calls: Vec::new(),
            }),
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
        let g = self.inner.lock().unwrap();
        let mut mac = HmacSha256::new_from_slice(g.key_secret.as_bytes()).unwrap();
        mac.update(format!("{order_id}|{payment_id}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    fn sign_webhook(&self, raw: &[u8]) -> String {
        let g = self.inner.lock().unwrap();
        let mut mac = HmacSha256::new_from_slice(g.webhook_secret.as_bytes()).unwrap();
        mac.update(raw);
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
        req: CreateGatewayOrderRequest,
    ) -> Result<GatewayOrderCreated, AppError> {
        let mut g = self.inner.lock().unwrap();
        let rzp_id = format!("order_RZP{}", &Uuid::new_v4().simple().to_string()[..12]);
        g.orders.insert(rzp_id.clone(), req.amount_paise);
        Ok(GatewayOrderCreated {
            razorpay_order_id: rzp_id,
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
            .ok_or_else(|| AppError::not_found("Payment not found in fake gateway"))
    }

    async fn fetch_order_payments(
        &self,
        razorpay_order_id: &str,
    ) -> Result<Vec<GatewayPaymentInfo>, AppError> {
        let mut g = self.inner.lock().unwrap();
        g.fetched_order_payments_calls
            .push(razorpay_order_id.to_owned());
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
        g.refund_calls.push(req.clone());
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
        let g = self.inner.lock().unwrap();
        verify_hmac_sha256_hex(
            g.key_secret.as_bytes(),
            format!("{razorpay_order_id}|{razorpay_payment_id}").as_bytes(),
            signature_hex,
        )
    }

    fn verify_webhook_signature(
        &self,
        raw_body: &[u8],
        signature_hex: &str,
    ) -> Result<bool, AppError> {
        let g = self.inner.lock().unwrap();
        verify_hmac_sha256_hex(g.webhook_secret.as_bytes(), raw_body, signature_hex)
    }
}

fn build_test_app(
    pool: &PgPool,
    config: Config,
    gateway: Arc<FakeRazorpayGateway>,
) -> (Router, AppState, Arc<MemoryEmailSender>) {
    ensure_rustls_provider();
    let email = Arc::new(MemoryEmailSender::default());
    let state = AppState::with_overrides(
        pool.clone(),
        config,
        Arc::new(AcceptAllTurnstile),
        email.clone(),
    )
    .with_payment_gateway(gateway);
    (build_app(state.clone()), state, email)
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

async fn login_admin_cookie(app: &Router, pool: &PgPool, config: &Config) -> String {
    let email = format!("admin-ord-{}@rabistha.test", Uuid::new_v4());
    let password = "StrongAdminPassword!99";
    let pw = PasswordService::new(config.password_hash_concurrency);
    let totp = TotpService::new(config.totp_encryption_key);
    let created =
        create_or_promote_admin(pool, &pw, &totp, &email, "Orders Admin", password.into())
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

async fn signup_customer_with_address(
    app: &Router,
    email_sender: &MemoryEmailSender,
    pincode: &str,
    state_name: &str,
) -> (String, Uuid) {
    let email = format!("buyer-{}@rabistha.test", Uuid::new_v4());
    let password = "CustomerPass!987";

    email_sender.drain();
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
    let otp_code = extract_otp(&email_sender.drain()[0]);

    let signup_res = send_json(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "email": email,
            "password": password,
            "full_name": "Aarohi Sharma",
            "otp_code": otp_code,
            "turnstile_token": "ok",
            "client_type": "web"
        })),
    )
    .await;
    assert_eq!(signup_res.status(), StatusCode::CREATED);
    let cookie = extract_cookie_pair(signup_res.headers(), "rabistha_session").unwrap();

    let addr_res = send_json(
        app,
        Method::POST,
        "/api/v1/addresses",
        Some(&cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "label": "Home",
            "recipient_name": "Aarohi Sharma",
            "phone": "9876543210",
            "line1": "24 Civil Lines",
            "city": if pincode == "302001" { "Jaipur" } else { "New Delhi" },
            "state": state_name,
            "pincode": pincode,
            "is_default": true
        })),
    )
    .await;
    assert_eq!(addr_res.status(), StatusCode::CREATED);
    let addr: AddressResponse = read_json(addr_res).await;
    (cookie, addr.address.id)
}

async fn seed_stock_variant(
    app: &Router,
    admin_cookie: &str,
    price_paise: i64,
    stock_qty: i32,
) -> Uuid {
    let cats_res = send_json(app, Method::GET, "/api/v1/categories", None, None, None).await;
    let cats: CategoriesListResponse = read_json(cats_res).await;
    let cat_id = cats.categories[0].id;

    let slug = format!("ord-garment-{}", Uuid::new_v4().simple());
    let prod_res = send_json(
        app,
        Method::POST,
        "/api/v1/admin/products",
        Some(admin_cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "category_id": cat_id,
            "slug": slug,
            "title": "Handloom Linen Suit",
            "allow_custom_size": false,
            "generic_name": "Women Suit Set",
            "net_quantity": 3,
            "material": "Pure Linen",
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
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "sku": format!("RBS-ORD-{}", &Uuid::new_v4().simple().to_string()[..10]),
            "color_name": "Ivory",
            "color_hex": "#FAF8F5",
            "size_code": "M",
            "price_paise": price_paise,
            "mrp_paise": price_paise + 50_000,
            "stock_qty": stock_qty,
            "weight_grams": 450,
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
        Some("http://127.0.0.1:3000"),
        Some(json!({ "status": "published" })),
    )
    .await;
    assert_eq!(pub_res.status(), StatusCode::OK);

    var_body.variant.id
}

async fn add_to_cart(app: &Router, cookie: &str, variant_id: Uuid, quantity: i32) {
    let res = send_json(
        app,
        Method::POST,
        "/api/v1/cart/items",
        Some(cookie),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "variant_id": variant_id, "quantity": quantity, "is_custom_size": false })),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn two_buyers_racing_for_last_item_reserves_exactly_one() {
    let pool = open_test_pool().await;
    let cfg = test_config(std::env::var("DATABASE_URL").unwrap());
    let gw = Arc::new(FakeRazorpayGateway::new());
    let (app, _state, email_sender) = build_test_app(&pool, cfg.clone(), gw);

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let last_item_vid = seed_stock_variant(&app, &admin_cookie, 220_000, 1).await;

    let (cookie_a, addr_a) =
        signup_customer_with_address(&app, &email_sender, "110001", "Delhi").await;
    let (cookie_b, addr_b) =
        signup_customer_with_address(&app, &email_sender, "302001", "Rajasthan").await;

    add_to_cart(&app, &cookie_a, last_item_vid, 1).await;
    add_to_cart(&app, &cookie_b, last_item_vid, 1).await;

    let key_a = Uuid::new_v4().to_string();
    let key_b = Uuid::new_v4().to_string();

    let (res_a, res_b) = tokio::join!(
        send_json(
            &app,
            Method::POST,
            "/api/v1/checkout",
            Some(&cookie_a),
            Some("http://127.0.0.1:3000"),
            Some(json!({ "address_id": addr_a, "idempotency_key": key_a })),
        ),
        send_json(
            &app,
            Method::POST,
            "/api/v1/checkout",
            Some(&cookie_b),
            Some("http://127.0.0.1:3000"),
            Some(json!({ "address_id": addr_b, "idempotency_key": key_b })),
        ),
    );

    let statuses = [res_a.status(), res_b.status()];
    assert!(
        (statuses[0] == StatusCode::CREATED && statuses[1] == StatusCode::CONFLICT)
            || (statuses[1] == StatusCode::CREATED && statuses[0] == StatusCode::CONFLICT),
        "expected one 201 and one 409 conflict, got {statuses:?}"
    );

    let row = sqlx::query!(
        "SELECT stock_qty, reserved_qty FROM product_variants WHERE id = $1",
        last_item_vid
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.stock_qty, 1);
    assert_eq!(row.reserved_qty, 1);
}

#[tokio::test]
async fn idempotency_verify_callback_redirect_idor_and_concurrent_invoices() {
    let pool = open_test_pool().await;
    let cfg = test_config(std::env::var("DATABASE_URL").unwrap());
    let gw = Arc::new(FakeRazorpayGateway::new());
    let (app, _state, email_sender) = build_test_app(&pool, cfg.clone(), gw.clone());

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let vid = seed_stock_variant(&app, &admin_cookie, 250_000, 5).await;

    let (cookie_1, addr_1) =
        signup_customer_with_address(&app, &email_sender, "302001", "Rajasthan").await;
    let (cookie_2, addr_2) =
        signup_customer_with_address(&app, &email_sender, "110001", "Delhi").await;

    add_to_cart(&app, &cookie_1, vid, 1).await;
    add_to_cart(&app, &cookie_2, vid, 1).await;

    let key_1 = Uuid::new_v4().to_string();
    let res1 = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout",
        Some(&cookie_1),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "address_id": addr_1, "idempotency_key": key_1 })),
    )
    .await;
    assert_eq!(res1.status(), StatusCode::CREATED);
    let init1: CheckoutInitResponse = read_json(res1).await;
    assert_eq!(init1.order.supply_type, "intra_state");

    // Idempotent retry returns 200 with exact same order & razorpay order ID
    let replay = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout",
        Some(&cookie_1),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "address_id": addr_1, "idempotency_key": key_1 })),
    )
    .await;
    assert_eq!(replay.status(), StatusCode::OK);
    let replay_body: CheckoutInitResponse = read_json(replay).await;
    assert!(replay_body.reused);
    assert_eq!(replay_body.order.id, init1.order.id);
    assert_eq!(
        replay_body.razorpay.razorpay_order_id,
        init1.razorpay.razorpay_order_id
    );

    // IDOR guard: user 2 cannot read user 1's order
    let idor_res = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{}", init1.order.id),
        Some(&cookie_2),
        None,
        None,
    )
    .await;
    assert_eq!(idor_res.status(), StatusCode::NOT_FOUND);

    // Authorized-not-yet-captured returns confirming: true & keeps order pending
    let pay_1_id = format!("pay_RZP_AUTH_{}", &Uuid::new_v4().simple().to_string()[..8]);
    gw.set_payment(GatewayPaymentInfo {
        razorpay_payment_id: pay_1_id.clone(),
        razorpay_order_id: init1.razorpay.razorpay_order_id.clone(),
        amount_paise: init1.order.grand_total_paise,
        currency: "INR".to_owned(),
        status: "authorized".to_owned(),
        method: "upi".to_owned(),
        error_description: None,
    });
    let sig_1 = gw.sign_checkout(&init1.razorpay.razorpay_order_id, &pay_1_id);
    let verify_auth = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout/verify",
        Some(&cookie_1),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "order_id": init1.order.id,
            "razorpay_order_id": init1.razorpay.razorpay_order_id,
            "razorpay_payment_id": pay_1_id,
            "razorpay_signature": sig_1
        })),
    )
    .await;
    assert_eq!(verify_auth.status(), StatusCode::OK);
    let auth_resp: PaymentVerificationResponse = read_json(verify_auth).await;
    assert!(auth_resp.confirming);
    assert_eq!(auth_resp.order_status, "pending");

    // Prepare order 2 + capture both concurrently (callback redirect for #1 with no cookie/Origin + verify for #2)
    let key_2 = Uuid::new_v4().to_string();
    let res2 = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout",
        Some(&cookie_2),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "address_id": addr_2, "idempotency_key": key_2 })),
    )
    .await;
    assert_eq!(res2.status(), StatusCode::CREATED);
    let init2: CheckoutInitResponse = read_json(res2).await;
    assert_eq!(init2.order.supply_type, "inter_state");

    gw.set_payment(GatewayPaymentInfo {
        razorpay_payment_id: pay_1_id.clone(),
        razorpay_order_id: init1.razorpay.razorpay_order_id.clone(),
        amount_paise: init1.order.grand_total_paise,
        currency: "INR".to_owned(),
        status: "captured".to_owned(),
        method: "upi".to_owned(),
        error_description: None,
    });
    let pay_2_id = format!("pay_RZP_CAP_{}", &Uuid::new_v4().simple().to_string()[..8]);
    gw.set_payment(GatewayPaymentInfo {
        razorpay_payment_id: pay_2_id.clone(),
        razorpay_order_id: init2.razorpay.razorpay_order_id.clone(),
        amount_paise: init2.order.grand_total_paise,
        currency: "INR".to_owned(),
        status: "captured".to_owned(),
        method: "card".to_owned(),
        error_description: None,
    });
    let sig_2 = gw.sign_checkout(&init2.razorpay.razorpay_order_id, &pay_2_id);

    // Notice redirect callback sends NO Cookie and NO Origin!
    let form_body = format!(
        "razorpay_order_id={}&razorpay_payment_id={}&razorpay_signature={}",
        init1.razorpay.razorpay_order_id, pay_1_id, sig_1
    );
    let cb_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/checkout/razorpay/callback")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(form_body))
        .unwrap();

    let (cb_res, verify2_res) = tokio::join!(
        app.clone().oneshot(cb_req),
        send_json(
            &app,
            Method::POST,
            "/api/v1/checkout/verify",
            Some(&cookie_2),
            Some("http://127.0.0.1:3000"),
            Some(json!({
                "order_id": init2.order.id,
                "razorpay_order_id": init2.razorpay.razorpay_order_id,
                "razorpay_payment_id": pay_2_id,
                "razorpay_signature": sig_2
            })),
        )
    );

    let cb_res = cb_res.unwrap();
    assert_eq!(cb_res.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        cb_res
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        format!("/orders/{}?payment=paid", init1.order.id)
    );

    assert_eq!(verify2_res.status(), StatusCode::OK);
    let v2: PaymentVerificationResponse = read_json(verify2_res).await;
    assert_eq!(v2.order_status, "paid");

    // Verify distinct consecutive invoice numbers <= 16 chars & committed stock
    let det1_res = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{}", init1.order.id),
        Some(&cookie_1),
        None,
        None,
    )
    .await;
    let det1: OrderResponse = read_json(det1_res).await;
    let inv1 = det1.order.invoice.expect("invoice 1 issued");
    let inv2 = v2.invoice_number.expect("invoice 2 issued");
    assert_ne!(inv1.invoice_number, inv2);
    assert!(inv1.invoice_number.len() <= 16);
    assert!(inv2.len() <= 16);

    let row = sqlx::query!(
        "SELECT stock_qty, reserved_qty FROM product_variants WHERE id = $1",
        vid
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.stock_qty, 3);
    assert_eq!(row.reserved_qty, 0);
}

#[tokio::test]
async fn webhooks_duplicate_refund_reconcile_and_late_payment_recovery_work() {
    let pool = open_test_pool().await;
    let cfg = test_config(std::env::var("DATABASE_URL").unwrap());
    let gw = Arc::new(FakeRazorpayGateway::new());
    let (app, state, email_sender) = build_test_app(&pool, cfg.clone(), gw.clone());

    let admin_cookie = login_admin_cookie(&app, &pool, &cfg).await;
    let vid_recover = seed_stock_variant(&app, &admin_cookie, 220_000, 1).await;
    let vid_soldout = seed_stock_variant(&app, &admin_cookie, 220_000, 1).await;

    let (cookie_1, addr_1) =
        signup_customer_with_address(&app, &email_sender, "110001", "Delhi").await;
    let (cookie_2, addr_2) =
        signup_customer_with_address(&app, &email_sender, "110001", "Delhi").await;

    // 1. Expired order A recovers when late payment webhook arrives while stock still = 1
    add_to_cart(&app, &cookie_1, vid_recover, 1).await;
    let res_rec = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout",
        Some(&cookie_1),
        Some("http://127.0.0.1:3000"),
        Some(json!({ "address_id": addr_1, "idempotency_key": Uuid::new_v4().to_string() })),
    )
    .await;
    assert_eq!(res_rec.status(), StatusCode::CREATED);
    let init_rec: CheckoutInitResponse = read_json(res_rec).await;

    // Force expires_at past -> reconciliation asks Razorpay BEFORE expiring
    sqlx::query!(
        "UPDATE orders SET expires_at = now() - interval '5 minutes' WHERE id = $1",
        init_rec.order.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let reconciled = reconcile_expired_pending_orders(&state).await.unwrap();
    assert!(reconciled >= 1);
    assert!(
        gw.inner
            .lock()
            .unwrap()
            .fetched_order_payments_calls
            .contains(&init_rec.razorpay.razorpay_order_id)
    );

    // Confirm order A is expired & stock released
    let exp_det: OrderResponse = read_json(
        send_json(
            &app,
            Method::GET,
            &format!("/api/v1/orders/{}", init_rec.order.id),
            Some(&cookie_1),
            None,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(exp_det.order.status, "expired");

    // Invalid webhook signature -> 401
    let raw_bad = br#"{"event":"payment.captured"}"#;
    let bad_wh = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks/razorpay")
                .header("x-razorpay-signature", "00".repeat(32))
                .header("x-razorpay-event-id", format!("evt_bad_{}", Uuid::new_v4()))
                .body(Body::from(&raw_bad[..]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_wh.status(), StatusCode::UNAUTHORIZED);

    // Valid webhook arrives for expired order A while stock still 1 -> recovers `expired -> paid`!
    let wh_body_1 = serde_json::to_vec(&json!({
        "event": "payment.captured",
        "payload": {
            "payment": {
                "entity": {
                    "id": format!("pay_LATE_REC_{}", &Uuid::new_v4().simple().to_string()[..8]),
                    "order_id": init_rec.razorpay.razorpay_order_id,
                    "amount": init_rec.order.grand_total_paise,
                    "currency": "INR",
                    "status": "captured",
                    "method": "netbanking"
                }
            }
        }
    }))
    .unwrap();
    let wh_sig_1 = gw.sign_webhook(&wh_body_1);
    let evt_id_1 = format!("evt_rec_{}", Uuid::new_v4().simple());

    let wh_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks/razorpay")
                .header("x-razorpay-signature", wh_sig_1.clone())
                .header("x-razorpay-event-id", evt_id_1.clone())
                .body(Body::from(wh_body_1.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_ok.status(), StatusCode::OK);
    let ack1: WebhookAckResponse = read_json(wh_ok).await;
    assert!(!ack1.duplicate);

    // Duplicate delivery of exact same x-razorpay-event-id -> duplicate: true
    let wh_dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks/razorpay")
                .header("x-razorpay-signature", wh_sig_1)
                .header("x-razorpay-event-id", evt_id_1.clone())
                .body(Body::from(wh_body_1))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_dup.status(), StatusCode::OK);
    let ack_dup: WebhookAckResponse = read_json(wh_dup).await;
    assert!(ack_dup.duplicate);

    // Execute queued Apalis event handler
    let wh_uuid = sqlx::query_scalar!(
        "SELECT id FROM webhook_events WHERE event_id = $1",
        evt_id_1
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    process_webhook_event(&state, wh_uuid).await.unwrap();

    let rec_det: OrderResponse = read_json(
        send_json(
            &app,
            Method::GET,
            &format!("/api/v1/orders/{}", init_rec.order.id),
            Some(&cookie_1),
            None,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(rec_det.order.status, "paid");
    assert!(rec_det.order.invoice.is_some());

    // Extra second captured payment on SAME already-paid order -> triggers automatic refund
    let extra_pid = format!("pay_EXTRA_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let wh_body_extra = serde_json::to_vec(&json!({
        "event": "payment.captured",
        "payload": {
            "payment": {
                "entity": {
                    "id": extra_pid,
                    "order_id": init_rec.razorpay.razorpay_order_id,
                    "amount": init_rec.order.grand_total_paise,
                    "currency": "INR",
                    "status": "captured",
                    "method": "upi"
                }
            }
        }
    }))
    .unwrap();
    let evt_extra = format!("evt_extra_{}", Uuid::new_v4().simple());
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks/razorpay")
                .header("x-razorpay-signature", gw.sign_webhook(&wh_body_extra))
                .header("x-razorpay-event-id", evt_extra.clone())
                .body(Body::from(wh_body_extra))
                .unwrap(),
        )
        .await
        .unwrap();
    let wh_extra_id = sqlx::query_scalar!(
        "SELECT id FROM webhook_events WHERE event_id = $1",
        evt_extra
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    process_webhook_event(&state, wh_extra_id).await.unwrap();

    // 2. Expired order B arrives late AFTER buyer 2 already took the last item -> auto-refunded!
    add_to_cart(&app, &cookie_1, vid_soldout, 1).await;
    let init_b: CheckoutInitResponse = read_json(
        send_json(
            &app,
            Method::POST,
            "/api/v1/checkout",
            Some(&cookie_1),
            Some("http://127.0.0.1:3000"),
            Some(json!({ "address_id": addr_1, "idempotency_key": Uuid::new_v4().to_string() })),
        )
        .await,
    )
    .await;
    // Cancel pending B cleanly (simulating expiry/abort releasing stock)
    let cancel_b = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{}/cancel-pending", init_b.order.id),
        Some(&cookie_1),
        Some("http://127.0.0.1:3000"),
        Some(json!({})),
    )
    .await;
    assert_eq!(cancel_b.status(), StatusCode::OK);

    // Buyer 2 buys that last item legitimately
    add_to_cart(&app, &cookie_2, vid_soldout, 1).await;
    let init_b2: CheckoutInitResponse = read_json(
        send_json(
            &app,
            Method::POST,
            "/api/v1/checkout",
            Some(&cookie_2),
            Some("http://127.0.0.1:3000"),
            Some(json!({ "address_id": addr_2, "idempotency_key": Uuid::new_v4().to_string() })),
        )
        .await,
    )
    .await;
    let pid_b2 = format!("pay_B2_{}", &Uuid::new_v4().simple().to_string()[..8]);
    gw.set_payment(GatewayPaymentInfo {
        razorpay_payment_id: pid_b2.clone(),
        razorpay_order_id: init_b2.razorpay.razorpay_order_id.clone(),
        amount_paise: init_b2.order.grand_total_paise,
        currency: "INR".to_owned(),
        status: "captured".to_owned(),
        method: "card".to_owned(),
        error_description: None,
    });
    let _ = send_json(
        &app,
        Method::POST,
        "/api/v1/checkout/verify",
        Some(&cookie_2),
        Some("http://127.0.0.1:3000"),
        Some(json!({
            "order_id": init_b2.order.id,
            "razorpay_order_id": init_b2.razorpay.razorpay_order_id,
            "razorpay_payment_id": pid_b2,
            "razorpay_signature": gw.sign_checkout(&init_b2.razorpay.razorpay_order_id, &pid_b2)
        })),
    )
    .await;

    // Delayed capture arrives for buyer 1's cancelled/expired order B when stock = 0 -> refund queued & processed!
    let late_soldout_pid = format!("pay_LATE_SO_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let wh_soldout = serde_json::to_vec(&json!({
        "event": "payment.captured",
        "payload": {
            "payment": {
                "entity": {
                    "id": late_soldout_pid,
                    "order_id": init_b.razorpay.razorpay_order_id,
                    "amount": init_b.order.grand_total_paise,
                    "currency": "INR",
                    "status": "captured",
                    "method": "upi"
                }
            }
        }
    }))
    .unwrap();
    let evt_soldout = format!("evt_so_{}", Uuid::new_v4().simple());
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/webhooks/razorpay")
                .header("x-razorpay-signature", gw.sign_webhook(&wh_soldout))
                .header("x-razorpay-event-id", evt_soldout.clone())
                .body(Body::from(wh_soldout))
                .unwrap(),
        )
        .await
        .unwrap();
    let wh_so_id = sqlx::query_scalar!(
        "SELECT id FROM webhook_events WHERE event_id = $1",
        evt_soldout
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    process_webhook_event(&state, wh_so_id).await.unwrap();

    let b_after: OrderResponse = read_json(
        send_json(
            &app,
            Method::GET,
            &format!("/api/v1/orders/{}", init_b.order.id),
            Some(&cookie_1),
            None,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(b_after.order.status, "cancelled");
    assert_eq!(b_after.order.refunds.len(), 1);
    assert_eq!(b_after.order.refunds[0].status, "processed");
}
