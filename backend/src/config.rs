use std::{fmt, net::IpAddr, str::FromStr, time::Duration};

use sqlx::postgres::PgConnectOptions;
use thiserror::Error;
use tracing_subscriber::EnvFilter;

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
        ])
    }

    #[test]
    fn loads_valid_config_and_redacts_database_url() {
        let env = valid_env();
        let cfg = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(cfg.is_ok(), "expected valid config, got {cfg:?}");

        if let Ok(cfg) = cfg {
            assert_eq!(cfg.app_env, AppEnv::Development);
            assert_eq!(cfg.api_port, 8080);
            assert_eq!(cfg.db_max_connections, 10);
            assert_eq!(cfg.db_acquire_timeout, Duration::from_secs(2));
            let debug_str = format!("{cfg:?}");
            assert!(!debug_str.contains("secret_pw"));
            assert!(debug_str.contains("[REDACTED]"));
        }
    }

    #[test]
    fn rejects_missing_required_var() {
        let mut env = valid_env();
        env.remove("DATABASE_URL");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(err, Err(ConfigError::Missing("DATABASE_URL"))));
    }

    #[test]
    fn rejects_zero_port_and_bad_database_url() {
        let mut env = valid_env();
        env.insert("API_PORT", "0");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "API_PORT",
                ..
            })
        ));

        let mut env = valid_env();
        env.insert("DATABASE_URL", "not-a-postgres-url");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "DATABASE_URL",
                ..
            })
        ));

        let mut env = valid_env();
        env.insert("DB_ACQUIRE_TIMEOUT_SECS", "15");
        env.insert("REQUEST_TIMEOUT_SECS", "15");
        let err = Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(
            err,
            Err(ConfigError::Invalid {
                name: "DB_ACQUIRE_TIMEOUT_SECS",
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
            assert_eq!(cfg.log_format, LogFormat::Pretty);
            assert_eq!(cfg.rust_log, "info,sqlx=info");
            let debug_str = format!("{cfg:?}");
            assert!(!debug_str.contains("secret_pw"));
            assert!(debug_str.contains("[REDACTED]"));
        }

        let empty_env: HashMap<&'static str, &'static str> = HashMap::new();
        let err = MigrateConfig::from_lookup(|k| empty_env.get(k).map(|v| (*v).to_owned()));
        assert!(matches!(err, Err(ConfigError::Missing("DATABASE_URL"))));
    }
}
