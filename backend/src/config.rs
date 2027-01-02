use std::{fmt, net::IpAddr, path::PathBuf, str::FromStr, time::Duration};

use sqlx::postgres::PgConnectOptions;
use thiserror::Error;
use tracing_subscriber::EnvFilter;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Staging,
    Production,
}

impl FromStr for AppEnv {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "development" => Ok(Self::Development),
            "staging" => Ok(Self::Staging),
            "production" => Ok(Self::Production),
            other => Err(format!(
                "expected one of development, staging, production; got '{other}'"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Pretty,
    Json,
}

impl FromStr for LogFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pretty" => Ok(Self::Pretty),
            "json" => Ok(Self::Json),
            other => Err(format!("expected one of pretty, json; got '{other}'")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnstileMode {
    Cloudflare,
    DevBypass,
}

impl FromStr for TurnstileMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cloudflare" => Ok(Self::Cloudflare),
            "dev_bypass" => Ok(Self::DevBypass),
            other => Err(format!(
                "expected one of cloudflare, dev_bypass; got '{other}'"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailMode {
    DevLog,
    SesUnconfigured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RazorpayMode {
    Unconfigured,
    Razorpay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum R2Mode {
    Local,
    R2,
}

impl FromStr for R2Mode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "r2" => Ok(Self::R2),
            other => Err(format!("expected one of local, r2; got '{other}'")),
        }
    }
}

impl FromStr for RazorpayMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "unconfigured" => Ok(Self::Unconfigured),
            "razorpay" => Ok(Self::Razorpay),
            other => Err(format!(
                "expected one of unconfigured, razorpay; got '{other}'"
            )),
        }
    }
}

impl FromStr for EmailMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "dev_log" => Ok(Self::DevLog),
            "ses_unconfigured" => Ok(Self::SesUnconfigured),
            other => Err(format!(
                "expected one of dev_log, ses_unconfigured; got '{other}'"
            )),
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub app_env: AppEnv,
    pub api_host: IpAddr,
    pub api_port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub db_acquire_timeout: Duration,
    pub request_timeout: Duration,
    pub body_limit_bytes: usize,
    pub log_format: LogFormat,
    pub rust_log: String,
    pub otp_hmac_secret: Vec<u8>,
    pub totp_encryption_key: [u8; 32],
    pub session_idle_duration: Duration,
    pub session_absolute_duration: Duration,
    pub cookie_secure: bool,
    pub trusted_origins: Vec<String>,
    pub trust_proxy_ip: bool,
    pub turnstile_mode: TurnstileMode,
    pub turnstile_secret_key: Option<String>,
    pub email_mode: EmailMode,
    pub password_hash_concurrency: usize,
    pub media_root: PathBuf,
    pub media_max_upload_bytes: usize,
    pub media_max_pixels: u64,
    pub vips_block_untrusted: bool,
    pub razorpay_mode: RazorpayMode,
    pub razorpay_key_id: Option<String>,
    pub razorpay_key_secret: Option<String>,
    pub razorpay_webhook_secret: Option<String>,
    pub r2_mode: R2Mode,
    pub private_media_root: PathBuf,
    pub r2_endpoint: Option<String>,
    pub r2_bucket: Option<String>,
    pub r2_access_key_id: Option<String>,
    pub r2_secret_access_key: Option<String>,
}

impl Config {
    #[must_use]
    pub fn session_cookie_name(&self) -> &'static str {
        if self.cookie_secure {
            "__Host-rabistha_session"
        } else {
            "rabistha_session"
        }
    }

    #[must_use]
    pub fn cart_cookie_name(&self) -> &'static str {
        if self.cookie_secure {
            "__Host-rabistha_cart"
        } else {
            "rabistha_cart"
        }
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("app_env", &self.app_env)
            .field("api_host", &self.api_host)
            .field("api_port", &self.api_port)
            .field("database_url", &"[REDACTED]")
            .field("db_max_connections", &self.db_max_connections)
            .field("db_acquire_timeout", &self.db_acquire_timeout)
            .field("request_timeout", &self.request_timeout)
            .field("body_limit_bytes", &self.body_limit_bytes)
            .field("log_format", &self.log_format)
            .field("rust_log", &self.rust_log)
            .field("otp_hmac_secret", &"[REDACTED]")
            .field("totp_encryption_key", &"[REDACTED]")
            .field("session_idle_duration", &self.session_idle_duration)
            .field("session_absolute_duration", &self.session_absolute_duration)
            .field("cookie_secure", &self.cookie_secure)
            .field("trusted_origins", &self.trusted_origins)
            .field("trust_proxy_ip", &self.trust_proxy_ip)
            .field("turnstile_mode", &self.turnstile_mode)
            .field(
                "turnstile_secret_key",
                &self.turnstile_secret_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("email_mode", &self.email_mode)
            .field("password_hash_concurrency", &self.password_hash_concurrency)
            .field("media_root", &self.media_root)
            .field("media_max_upload_bytes", &self.media_max_upload_bytes)
            .field("media_max_pixels", &self.media_max_pixels)
            .field("vips_block_untrusted", &self.vips_block_untrusted)
            .field("razorpay_mode", &self.razorpay_mode)
            .field("razorpay_key_id", &self.razorpay_key_id)
            .field(
                "razorpay_key_secret",
                &self.razorpay_key_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "razorpay_webhook_secret",
                &self.razorpay_webhook_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field("r2_mode", &self.r2_mode)
            .field("private_media_root", &self.private_media_root)
            .field("r2_endpoint", &self.r2_endpoint)
            .field("r2_bucket", &self.r2_bucket)
            .field(
                "r2_access_key_id",
                &self.r2_access_key_id.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "r2_secret_access_key",
                &self.r2_secret_access_key.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

#[derive(Clone)]
pub struct MigrateConfig {
    pub database_url: String,
    pub db_acquire_timeout: Duration,
    pub log_format: LogFormat,
    pub rust_log: String,
}

impl fmt::Debug for MigrateConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MigrateConfig")
            .field("database_url", &"[REDACTED]")
            .field("db_acquire_timeout", &self.db_acquire_timeout)
            .field("log_format", &self.log_format)
            .field("rust_log", &self.rust_log)
            .finish()
    }
}

#[derive(Clone)]
pub struct AdminCliConfig {
    pub database_url: String,
    pub totp_encryption_key: [u8; 32],
    pub db_acquire_timeout: Duration,
    pub log_format: LogFormat,
    pub rust_log: String,
    pub password_hash_concurrency: usize,
}

impl fmt::Debug for AdminCliConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminCliConfig")
            .field("database_url", &"[REDACTED]")
            .field("totp_encryption_key", &"[REDACTED]")
            .field("db_acquire_timeout", &self.db_acquire_timeout)
            .field("log_format", &self.log_format)
            .field("rust_log", &self.rust_log)
            .field("password_hash_concurrency", &self.password_hash_concurrency)
            .finish()
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(&'static str),
    #[error("invalid environment variable {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let app_env: AppEnv = parse_var(&lookup, "APP_ENV")?;
        let api_host: IpAddr = parse_var(&lookup, "API_HOST")?;
        let api_port: u16 = parse_bounded_u64(&lookup, "API_PORT", 1, u64::from(u16::MAX))? as u16;

        let database_url = require_non_empty(&lookup, "DATABASE_URL")?;
        PgConnectOptions::from_str(&database_url).map_err(|err| ConfigError::Invalid {
            name: "DATABASE_URL",
            reason: err.to_string(),
        })?;

        let db_max_connections = parse_bounded_u64(&lookup, "DB_MAX_CONNECTIONS", 1, 50)? as u32;
        let db_acquire_timeout_secs = parse_bounded_u64(&lookup, "DB_ACQUIRE_TIMEOUT_SECS", 1, 30)?;
        let request_timeout_secs = parse_bounded_u64(&lookup, "REQUEST_TIMEOUT_SECS", 1, 120)?;
        if db_acquire_timeout_secs >= request_timeout_secs {
            return Err(ConfigError::Invalid {
                name: "DB_ACQUIRE_TIMEOUT_SECS",
                reason: format!(
                    "must be less than REQUEST_TIMEOUT_SECS ({request_timeout_secs}), got {db_acquire_timeout_secs}"
                ),
            });
        }
        let body_limit_bytes =
            parse_bounded_u64(&lookup, "BODY_LIMIT_BYTES", 1, 104_857_600)? as usize;

        let log_format: LogFormat = parse_var(&lookup, "LOG_FORMAT")?;
        let rust_log = require_non_empty(&lookup, "RUST_LOG")?;
        EnvFilter::try_new(&rust_log).map_err(|err| ConfigError::Invalid {
            name: "RUST_LOG",
            reason: err.to_string(),
        })?;

        let otp_hmac_secret = parse_otp_hmac_secret(&lookup)?;
        let totp_encryption_key = parse_totp_key(&lookup)?;

        let session_idle_minutes = parse_bounded_u64(&lookup, "SESSION_IDLE_MINUTES", 1, 43_200)?;
        let session_absolute_days = parse_bounded_u64(&lookup, "SESSION_ABSOLUTE_DAYS", 1, 365)?;
        let session_idle_duration = Duration::from_secs(session_idle_minutes * 60);
        let session_absolute_duration = Duration::from_secs(session_absolute_days * 86_400);
        if session_idle_duration > session_absolute_duration {
            return Err(ConfigError::Invalid {
                name: "SESSION_IDLE_MINUTES",
                reason: "must not exceed SESSION_ABSOLUTE_DAYS".to_owned(),
            });
        }

        let cookie_secure: bool = parse_var(&lookup, "COOKIE_SECURE")?;
        if app_env != AppEnv::Development && !cookie_secure {
            return Err(ConfigError::Invalid {
                name: "COOKIE_SECURE",
                reason: "must be true in staging and production".to_owned(),
            });
        }

        let trusted_origins = parse_trusted_origins(&lookup)?;
        let trust_proxy_ip: bool = parse_var(&lookup, "TRUST_PROXY_IP")?;

        let turnstile_mode: TurnstileMode = parse_var(&lookup, "TURNSTILE_MODE")?;
        if app_env != AppEnv::Development && turnstile_mode == TurnstileMode::DevBypass {
            return Err(ConfigError::Invalid {
                name: "TURNSTILE_MODE",
                reason: "dev_bypass is forbidden in staging and production".to_owned(),
            });
        }

        let turnstile_secret_key = match turnstile_mode {
            TurnstileMode::Cloudflare => Some(require_non_empty(&lookup, "TURNSTILE_SECRET_KEY")?),
            TurnstileMode::DevBypass => lookup("TURNSTILE_SECRET_KEY")
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
        };

        let email_mode: EmailMode = parse_var(&lookup, "EMAIL_MODE")?;
        if app_env != AppEnv::Development && email_mode == EmailMode::DevLog {
            return Err(ConfigError::Invalid {
                name: "EMAIL_MODE",
                reason: "dev_log is forbidden in staging and production".to_owned(),
            });
        }

        let password_hash_concurrency =
            parse_bounded_u64(&lookup, "PASSWORD_HASH_CONCURRENCY", 1, 8)? as usize;

        let media_root = PathBuf::from(require_non_empty(&lookup, "MEDIA_ROOT")?);
        let media_max_upload_bytes =
            parse_bounded_u64(&lookup, "MEDIA_MAX_UPLOAD_BYTES", 1024, 52_428_800)? as usize;
        let media_max_pixels = parse_bounded_u64(&lookup, "MEDIA_MAX_PIXELS", 10_000, 100_000_000)?;
        let vips_block_untrusted = matches!(
            lookup("VIPS_BLOCK_UNTRUSTED").as_deref().map(str::trim),
            Some("1" | "true" | "TRUE")
        );
        if app_env != AppEnv::Development && !vips_block_untrusted {
            return Err(ConfigError::Invalid {
                name: "VIPS_BLOCK_UNTRUSTED",
                reason: "must be set to 1 in staging and production".to_owned(),
            });
        }

        let razorpay_mode = match lookup("RAZORPAY_MODE") {
            Some(raw) if !raw.trim().is_empty() => {
                raw.trim()
                    .parse::<RazorpayMode>()
                    .map_err(|reason| ConfigError::Invalid {
                        name: "RAZORPAY_MODE",
                        reason,
                    })?
            }
            _ => RazorpayMode::Unconfigured,
        };
        if app_env != AppEnv::Development && razorpay_mode == RazorpayMode::Unconfigured {
            return Err(ConfigError::Invalid {
                name: "RAZORPAY_MODE",
                reason: "unconfigured is forbidden in staging and production".to_owned(),
            });
        }
        let (razorpay_key_id, razorpay_key_secret, razorpay_webhook_secret) = match razorpay_mode {
            RazorpayMode::Razorpay => (
                Some(require_non_empty(&lookup, "RAZORPAY_KEY_ID")?),
                Some(require_non_empty(&lookup, "RAZORPAY_KEY_SECRET")?),
                Some(require_non_empty(&lookup, "RAZORPAY_WEBHOOK_SECRET")?),
            ),
            RazorpayMode::Unconfigured => (
                lookup("RAZORPAY_KEY_ID")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                lookup("RAZORPAY_KEY_SECRET")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                lookup("RAZORPAY_WEBHOOK_SECRET")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
            ),
        };

        let r2_mode = match lookup("R2_MODE") {
            Some(raw) if !raw.trim().is_empty() => {
                raw.trim()
                    .parse::<R2Mode>()
                    .map_err(|reason| ConfigError::Invalid {
                        name: "R2_MODE",
                        reason,
                    })?
            }
            _ => R2Mode::Local,
        };
        if app_env != AppEnv::Development && r2_mode == R2Mode::Local {
            return Err(ConfigError::Invalid {
                name: "R2_MODE",
                reason: "local private storage is forbidden in staging and production; set r2"
                    .to_owned(),
            });
        }

        let private_media_root = match lookup("PRIVATE_MEDIA_ROOT") {
            Some(raw) if !raw.trim().is_empty() => PathBuf::from(raw.trim()),
            _ => media_root.with_file_name("private_media"),
        };
        if private_media_root.starts_with(&media_root) {
            return Err(ConfigError::Invalid {
                name: "PRIVATE_MEDIA_ROOT",
                reason: "private media directory must stay outside public MEDIA_ROOT".to_owned(),
            });
        }

        let (r2_endpoint, r2_bucket, r2_access_key_id, r2_secret_access_key) = match r2_mode {
            R2Mode::R2 => {
                let endpoint = require_non_empty(&lookup, "R2_ENDPOINT")?;
                let parsed = Url::parse(&endpoint).map_err(|err| ConfigError::Invalid {
                    name: "R2_ENDPOINT",
                    reason: format!("invalid R2 endpoint URL: {err}"),
                })?;
                if parsed.scheme() != "https" || parsed.host_str().is_none() {
                    return Err(ConfigError::Invalid {
                        name: "R2_ENDPOINT",
                        reason: "must be an https:// endpoint URL".to_owned(),
                    });
                }
                let bucket = require_non_empty(&lookup, "R2_BUCKET")?;
                if !(3..=63).contains(&bucket.len())
                    || !bucket.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.'
                    })
                {
                    return Err(ConfigError::Invalid {
                        name: "R2_BUCKET",
                        reason: "bucket name must be 3-63 lowercase ASCII characters, digits, '-', or '.'"
                            .to_owned(),
                    });
                }
                (
                    Some(endpoint.trim_end_matches('/').to_owned()),
                    Some(bucket),
                    Some(require_non_empty(&lookup, "R2_ACCESS_KEY_ID")?),
                    Some(require_non_empty(&lookup, "R2_SECRET_ACCESS_KEY")?),
                )
            }
            R2Mode::Local => (
                lookup("R2_ENDPOINT")
                    .map(|s| s.trim().trim_end_matches('/').to_owned())
                    .filter(|s| !s.is_empty()),
                lookup("R2_BUCKET")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                lookup("R2_ACCESS_KEY_ID")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                lookup("R2_SECRET_ACCESS_KEY")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
            ),
        };

        Ok(Self {
            app_env,
            api_host,
            api_port,
            database_url,
            db_max_connections,
            db_acquire_timeout: Duration::from_secs(db_acquire_timeout_secs),
            request_timeout: Duration::from_secs(request_timeout_secs),
            body_limit_bytes,
            log_format,
            rust_log,
            otp_hmac_secret,
            totp_encryption_key,
            session_idle_duration,
            session_absolute_duration,
            cookie_secure,
            trusted_origins,
            trust_proxy_ip,
            turnstile_mode,
            turnstile_secret_key,
            email_mode,
            password_hash_concurrency,
            media_root,
            media_max_upload_bytes,
            media_max_pixels,
            vips_block_untrusted,
            razorpay_mode,
            razorpay_key_id,
            razorpay_key_secret,
            razorpay_webhook_secret,
            r2_mode,
            private_media_root,
            r2_endpoint,
            r2_bucket,
            r2_access_key_id,
            r2_secret_access_key,
        })
    }
}

impl MigrateConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let database_url = require_non_empty(&lookup, "DATABASE_URL")?;
        PgConnectOptions::from_str(&database_url).map_err(|err| ConfigError::Invalid {
            name: "DATABASE_URL",
            reason: err.to_string(),
        })?;

        let db_acquire_timeout_secs = match lookup("DB_ACQUIRE_TIMEOUT_SECS") {
            Some(raw) if !raw.trim().is_empty() => {
                parse_bounded_u64(&lookup, "DB_ACQUIRE_TIMEOUT_SECS", 1, 30)?
            }
            _ => 5,
        };

        let log_format = match lookup("LOG_FORMAT") {
            Some(raw) if !raw.trim().is_empty() => parse_var(&lookup, "LOG_FORMAT")?,
            _ => LogFormat::Pretty,
        };

        let rust_log = match lookup("RUST_LOG") {
            Some(raw) if !raw.trim().is_empty() => {
                let value = raw.trim().to_owned();
                EnvFilter::try_new(&value).map_err(|err| ConfigError::Invalid {
                    name: "RUST_LOG",
                    reason: err.to_string(),
                })?;
                value
            }
            _ => "info,sqlx=info".to_owned(),
        };

        Ok(Self {
            database_url,
            db_acquire_timeout: Duration::from_secs(db_acquire_timeout_secs),
            log_format,
            rust_log,
        })
    }
}

impl AdminCliConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let migrate = MigrateConfig::from_lookup(&lookup)?;
        let totp_encryption_key = parse_totp_key(&lookup)?;
        let password_hash_concurrency = match lookup("PASSWORD_HASH_CONCURRENCY") {
            Some(raw) if !raw.trim().is_empty() => {
                parse_bounded_u64(&lookup, "PASSWORD_HASH_CONCURRENCY", 1, 8)? as usize
            }
            _ => 1,
        };

        Ok(Self {
            database_url: migrate.database_url,
            totp_encryption_key,
            db_acquire_timeout: migrate.db_acquire_timeout,
            log_format: migrate.log_format,
            rust_log: migrate.rust_log,
            password_hash_concurrency,
        })
    }
}

fn parse_otp_hmac_secret(lookup: &impl Fn(&str) -> Option<String>) -> Result<Vec<u8>, ConfigError> {
    let raw = require_non_empty(lookup, "OTP_HMAC_SECRET")?;
    let bytes = raw.into_bytes();
    if bytes.len() < 32 {
        return Err(ConfigError::Invalid {
            name: "OTP_HMAC_SECRET",
            reason: "must be at least 32 bytes".to_owned(),
        });
    }
    Ok(bytes)
}

fn parse_totp_key(lookup: &impl Fn(&str) -> Option<String>) -> Result<[u8; 32], ConfigError> {
    let raw = require_non_empty(lookup, "TOTP_ENCRYPTION_KEY")?;
    let decoded = hex::decode(&raw).map_err(|err| ConfigError::Invalid {
        name: "TOTP_ENCRYPTION_KEY",
        reason: format!("must be 64 hex characters (32 bytes): {err}"),
    })?;
    let key: [u8; 32] = decoded.try_into().map_err(|_| ConfigError::Invalid {
        name: "TOTP_ENCRYPTION_KEY",
        reason: "must decode to exactly 32 bytes (64 hex characters)".to_owned(),
    })?;
    Ok(key)
}

fn parse_trusted_origins(
    lookup: &impl Fn(&str) -> Option<String>,
) -> Result<Vec<String>, ConfigError> {
    let raw = require_non_empty(lookup, "TRUSTED_ORIGINS")?;
    let mut origins = Vec::new();
    for item in raw.split(',') {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = Url::parse(trimmed).map_err(|err| ConfigError::Invalid {
            name: "TRUSTED_ORIGINS",
            reason: format!("invalid origin '{trimmed}': {err}"),
        })?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(ConfigError::Invalid {
                name: "TRUSTED_ORIGINS",
                reason: format!("origin '{trimmed}' must use http or https"),
            });
        }
        if parsed.path() != "/" || parsed.query().is_some() || parsed.fragment().is_some() {
            return Err(ConfigError::Invalid {
                name: "TRUSTED_ORIGINS",
                reason: format!("origin '{trimmed}' must not include a path, query, or fragment"),
            });
        }
        origins.push(parsed.origin().ascii_serialization());
    }
    if origins.is_empty() {
        return Err(ConfigError::Missing("TRUSTED_ORIGINS"));
    }
    Ok(origins)
}

fn require_non_empty(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
) -> Result<String, ConfigError> {
    let raw = lookup(name).ok_or(ConfigError::Missing(name))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::Missing(name));
    }
    Ok(trimmed.to_owned())
}

fn parse_var<T>(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    let raw = require_non_empty(lookup, name)?;
    raw.parse::<T>().map_err(|err| ConfigError::Invalid {
        name,
        reason: err.to_string(),
    })
}

fn parse_bounded_u64(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    min: u64,
    max: u64,
) -> Result<u64, ConfigError> {
    let value: u64 = parse_var(lookup, name)?;
    if value < min || value > max {
        return Err(ConfigError::Invalid {
            name,
            reason: format!("must be between {min} and {max}, got {value}"),
        });
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn valid_env() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("APP_ENV", "development"),
            ("API_HOST", "127.0.0.1"),
            ("API_PORT", "8080"),
            (
                "DATABASE_URL",
                "postgres://rabistha:secret_pw@127.0.0.1:5432/rabistha_dev",
            ),
            ("DB_MAX_CONNECTIONS", "10"),
            ("DB_ACQUIRE_TIMEOUT_SECS", "2"),
            ("REQUEST_TIMEOUT_SECS", "15"),
            ("BODY_LIMIT_BYTES", "1048576"),
            ("LOG_FORMAT", "pretty"),
            ("RUST_LOG", "info,rabistha_backend=debug"),
            ("OTP_HMAC_SECRET", "super_secret_otp_hmac_key_at_least_32b"),
            (
                "TOTP_ENCRYPTION_KEY",
                "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            ),
            ("SESSION_IDLE_MINUTES", "60"),
            ("SESSION_ABSOLUTE_DAYS", "30"),
            ("COOKIE_SECURE", "false"),
            (
                "TRUSTED_ORIGINS",
                "http://127.0.0.1:3000,http://localhost:3000",
            ),
            ("TRUST_PROXY_IP", "true"),
            ("TURNSTILE_MODE", "dev_bypass"),
            ("TURNSTILE_SECRET_KEY", "turnstile_secret_value"),
            ("EMAIL_MODE", "dev_log"),
            ("PASSWORD_HASH_CONCURRENCY", "2"),
            ("MEDIA_ROOT", "./data/media"),
            ("MEDIA_MAX_UPLOAD_BYTES", "15728640"),
            ("MEDIA_MAX_PIXELS", "40000000"),
            ("VIPS_BLOCK_UNTRUSTED", "1"),
            ("RAZORPAY_MODE", "unconfigured"),
            ("RAZORPAY_KEY_SECRET", "rzp_secret_value"),
            ("RAZORPAY_WEBHOOK_SECRET", "rzp_webhook_secret_value"),
            ("R2_MODE", "local"),
            ("PRIVATE_MEDIA_ROOT", "./data/private_media"),
            ("R2_ACCESS_KEY_ID", "r2_access_key_secret_value"),
            ("R2_SECRET_ACCESS_KEY", "r2_secret_key_secret_value"),
        ])
    }

    #[test]
    fn loads_valid_config_and_redacts_secrets() {
        let env = valid_env();
        let cfg = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(cfg.is_ok(), "expected valid config, got {cfg:?}");

        if let Ok(cfg) = cfg {
            assert_eq!(cfg.app_env, AppEnv::Development);
            assert_eq!(cfg.api_port, 8080);
            assert_eq!(cfg.session_cookie_name(), "rabistha_session");
            let debug_str = format!("{cfg:?}");
            assert!(!debug_str.contains("secret_pw"));
            assert!(!debug_str.contains("super_secret_otp_hmac_key"));
            assert!(!debug_str.contains("0011223344556677"));
            assert!(!debug_str.contains("turnstile_secret_value"));
            assert!(!debug_str.contains("rzp_secret_value"));
            assert!(!debug_str.contains("rzp_webhook_secret_value"));
            assert!(!debug_str.contains("r2_access_key_secret_value"));
            assert!(!debug_str.contains("r2_secret_key_secret_value"));
            assert!(debug_str.contains("[REDACTED]"));
        }
    }

    #[test]
    fn rejects_private_media_inside_public_media_root() {
        let mut env = valid_env();
        env.insert("PRIVATE_MEDIA_ROOT", "./data/media/returns");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "PRIVATE_MEDIA_ROOT",
                ..
            })
        ));
    }

    #[test]
    fn rejects_missing_required_var() {
        let mut env = valid_env();
        env.remove("DATABASE_URL");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(err, Err(ConfigError::Missing("DATABASE_URL"))));

        let mut env = valid_env();
        env.remove("TOTP_ENCRYPTION_KEY");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Missing("TOTP_ENCRYPTION_KEY"))
        ));
    }

    #[test]
    fn rejects_insecure_settings_in_production_and_invalid_values() {
        let mut env = valid_env();
        env.insert("APP_ENV", "production");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "COOKIE_SECURE",
                ..
            })
        ));

        let mut env = valid_env();
        env.insert("APP_ENV", "production");
        env.insert("COOKIE_SECURE", "true");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "TURNSTILE_MODE",
                ..
            })
        ));

        let mut env = valid_env();
        env.insert("APP_ENV", "production");
        env.insert("COOKIE_SECURE", "true");
        env.insert("TURNSTILE_MODE", "cloudflare");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "EMAIL_MODE",
                ..
            })
        ));

        let mut env = valid_env();
        env.insert("TOTP_ENCRYPTION_KEY", "abcd");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "TOTP_ENCRYPTION_KEY",
                ..
            })
        ));
    }

    #[test]
    fn migrate_config_requires_only_database_url_and_redacts_secret() {
        let env = HashMap::from([(
            "DATABASE_URL",
            "postgres://rabistha:secret_pw@127.0.0.1:5432/rabistha_test",
        )]);
        let cfg = MigrateConfig::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(cfg.is_ok(), "expected valid migrate config, got {cfg:?}");
        if let Ok(cfg) = cfg {
            assert_eq!(cfg.db_acquire_timeout, Duration::from_secs(5));
            let debug_str = format!("{cfg:?}");
            assert!(!debug_str.contains("secret_pw"));
            assert!(debug_str.contains("[REDACTED]"));
        }

        let empty_env: HashMap<&'static str, &'static str> = HashMap::new();
        let err = MigrateConfig::from_lookup(|k| empty_env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(err, Err(ConfigError::Missing("DATABASE_URL"))));
    }
}
