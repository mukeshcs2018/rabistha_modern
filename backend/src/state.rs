use std::{
    str::FromStr,
    sync::{Arc, Once},
};

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

use crate::{
    config::{Config, EmailMode, RazorpayMode, TurnstileMode},
    error::AppError,
    modules::{
        auth::{
            email::{DevLogEmailSender, EmailSender, UnconfiguredEmailSender},
            otp::OtpService,
            password::PasswordService,
            totp::TotpService,
            turnstile::{
                CloudflareTurnstileVerifier, DevBypassTurnstileVerifier, TurnstileVerifier,
            },
        },
        payments::gateway::{PaymentGateway, RazorpayHttpGateway, UnconfiguredPaymentGateway},
    },
};

static RUSTLS_PROVIDER: Once = Once::new();

#[allow(deprecated)]
pub fn ensure_rustls_provider() {
    // Stay on `ring` so reqwest shares the same rustls crypto provider already enabled by sqlx (`tls-rustls`).
    RUSTLS_PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub passwords: PasswordService,
    pub otp: OtpService,
    pub totp: TotpService,
    pub turnstile: Arc<dyn TurnstileVerifier>,
    pub email: Arc<dyn EmailSender>,
    pub payment_gateway: Arc<dyn PaymentGateway>,
}

impl AppState {
    pub fn from_config(db: PgPool, config: Config) -> Result<Self, AppError> {
        ensure_rustls_provider();

        let turnstile: Arc<dyn TurnstileVerifier> = match config.turnstile_mode {
            TurnstileMode::Cloudflare => {
                let secret = config
                    .turnstile_secret_key
                    .clone()
                    .ok_or(AppError::Internal)?;
                Arc::new(CloudflareTurnstileVerifier::new(secret)?)
            }
            TurnstileMode::DevBypass => Arc::new(DevBypassTurnstileVerifier),
        };

        let email: Arc<dyn EmailSender> = match config.email_mode {
            EmailMode::DevLog => Arc::new(DevLogEmailSender),
            EmailMode::SesUnconfigured => Arc::new(UnconfiguredEmailSender),
        };

        let payment_gateway: Arc<dyn PaymentGateway> = match config.razorpay_mode {
            RazorpayMode::Razorpay => {
                let key_id = config.razorpay_key_id.clone().ok_or(AppError::Internal)?;
                let key_secret = config
                    .razorpay_key_secret
                    .clone()
                    .ok_or(AppError::Internal)?;
                let webhook_secret = config
                    .razorpay_webhook_secret
                    .clone()
                    .ok_or(AppError::Internal)?;
                Arc::new(RazorpayHttpGateway::new(
                    key_id,
                    key_secret,
                    webhook_secret,
                )?)
            }
            RazorpayMode::Unconfigured => Arc::new(UnconfiguredPaymentGateway),
        };

        let passwords = PasswordService::new(config.password_hash_concurrency);
        let otp = OtpService::new(config.otp_hmac_secret.clone());
        let totp = TotpService::new(config.totp_encryption_key);

        Ok(Self {
            db,
            config: Arc::new(config),
            passwords,
            otp,
            totp,
            turnstile,
            email,
            payment_gateway,
        })
    }

    #[must_use]
    pub fn with_overrides(
        db: PgPool,
        config: Config,
        turnstile: Arc<dyn TurnstileVerifier>,
        email: Arc<dyn EmailSender>,
    ) -> Self {
        let passwords = PasswordService::new(config.password_hash_concurrency);
        let otp = OtpService::new(config.otp_hmac_secret.clone());
        let totp = TotpService::new(config.totp_encryption_key);

        Self {
            db,
            config: Arc::new(config),
            passwords,
            otp,
            totp,
            turnstile,
            email,
            payment_gateway: Arc::new(UnconfiguredPaymentGateway),
        }
    }

    #[must_use]
    pub fn with_payment_gateway(mut self, payment_gateway: Arc<dyn PaymentGateway>) -> Self {
        self.payment_gateway = payment_gateway;
        self
    }
}

/// Creates a lazy PostgreSQL pool so `/health/live` works even when PostgreSQL is offline.
pub fn create_lazy_pool(config: &Config) -> Result<PgPool, sqlx::Error> {
    let connect_options = PgConnectOptions::from_str(&config.database_url)?;

    Ok(PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(config.db_acquire_timeout)
        .connect_lazy_with(connect_options))
}
