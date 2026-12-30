use std::{net::IpAddr, time::Duration};

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::AppError;

#[async_trait]
pub trait TurnstileVerifier: Send + Sync {
    async fn verify(&self, token: &str, client_ip: Option<IpAddr>) -> Result<(), AppError>;
}

pub struct DevBypassTurnstileVerifier;

#[async_trait]
impl TurnstileVerifier for DevBypassTurnstileVerifier {
    async fn verify(&self, token: &str, _client_ip: Option<IpAddr>) -> Result<(), AppError> {
        if token.trim().is_empty() {
            return Err(AppError::bad_request(
                "Human verification token is required.",
            ));
        }
        Ok(())
    }
}

pub struct CloudflareTurnstileVerifier {
    client: reqwest::Client,
    secret_key: String,
    endpoint: String,
}

#[derive(Deserialize)]
struct SiteVerifyResponse {
    success: bool,
    #[serde(default, rename = "error-codes")]
    error_codes: Vec<String>,
}

impl CloudflareTurnstileVerifier {
    pub fn new(secret_key: String) -> Result<Self, AppError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "failed to initialize Turnstile HTTP client");
                AppError::Internal
            })?;

        Ok(Self {
            client,
            secret_key,
            endpoint: "https://challenges.cloudflare.com/turnstile/v0/siteverify".to_owned(),
        })
    }
}

#[async_trait]
impl TurnstileVerifier for CloudflareTurnstileVerifier {
    async fn verify(&self, token: &str, client_ip: Option<IpAddr>) -> Result<(), AppError> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(AppError::bad_request(
                "Human verification token is required.",
            ));
        }

        let ip_str = client_ip.map(|ip| ip.to_string());
        let mut form: Vec<(&str, &str)> = vec![("secret", &self.secret_key), ("response", trimmed)];
        if let Some(ip) = ip_str.as_deref() {
            form.push(("remoteip", ip));
        }

        let resp = self
            .client
            .post(&self.endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|err| {
                tracing::warn!(error = %err, "Turnstile verification request failed");
                AppError::service_unavailable("Verification service temporarily unavailable.")
            })?;

        if !resp.status().is_success() {
            tracing::warn!(status = %resp.status(), "Turnstile verification returned non-2xx");
            return Err(AppError::service_unavailable(
                "Verification service temporarily unavailable.",
            ));
        }

        let body: SiteVerifyResponse = resp.json().await.map_err(|err| {
            tracing::warn!(error = %err, "failed to decode Turnstile response");
            AppError::service_unavailable("Verification service temporarily unavailable.")
        })?;

        if !body.success {
            tracing::info!(error_codes = ?body.error_codes, "Turnstile verification rejected");
            return Err(AppError::forbidden("Human verification failed."));
        }

        Ok(())
    }
}
