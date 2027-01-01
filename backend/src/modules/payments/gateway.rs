use std::time::Duration;

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone)]
pub struct CreateGatewayOrderRequest {
    pub receipt: String,
    pub amount_paise: i64,
    pub currency: String,
    pub internal_order_id: String,
}

#[derive(Debug, Clone)]
pub struct GatewayOrderCreated {
    pub razorpay_order_id: String,
}

#[derive(Debug, Clone)]
pub struct GatewayPaymentInfo {
    pub razorpay_payment_id: String,
    pub razorpay_order_id: String,
    pub amount_paise: i64,
    pub currency: String,
    pub status: String,
    pub method: String,
    pub error_description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreateGatewayRefundRequest {
    pub razorpay_payment_id: String,
    pub amount_paise: i64,
    pub internal_refund_key: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct GatewayRefundCreated {
    pub razorpay_refund_id: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct GatewayRefundInfo {
    pub razorpay_refund_id: String,
    pub amount_paise: i64,
    pub status: String,
    pub internal_refund_key: Option<String>,
}

#[async_trait]
pub trait PaymentGateway: Send + Sync {
    fn public_key_id(&self) -> Option<&str>;

    async fn create_order(
        &self,
        req: CreateGatewayOrderRequest,
    ) -> Result<GatewayOrderCreated, AppError>;

    async fn fetch_payment(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<GatewayPaymentInfo, AppError>;

    async fn fetch_order_payments(
        &self,
        razorpay_order_id: &str,
    ) -> Result<Vec<GatewayPaymentInfo>, AppError>;

    async fn fetch_payment_refunds(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<Vec<GatewayRefundInfo>, AppError>;

    async fn create_refund(
        &self,
        req: CreateGatewayRefundRequest,
    ) -> Result<GatewayRefundCreated, AppError>;

    fn verify_checkout_signature(
        &self,
        razorpay_order_id: &str,
        razorpay_payment_id: &str,
        signature_hex: &str,
    ) -> Result<bool, AppError>;

    fn verify_webhook_signature(
        &self,
        raw_body: &[u8],
        signature_hex: &str,
    ) -> Result<bool, AppError>;
}

pub fn verify_hmac_sha256_hex(
    secret: &[u8],
    message: &[u8],
    signature_hex: &str,
) -> Result<bool, AppError> {
    let trimmed = signature_hex.trim();
    if trimmed.is_empty() || trimmed.len() != 64 {
        return Ok(false);
    }
    let Ok(provided_bytes) = hex::decode(trimmed) else {
        return Ok(false);
    };
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|err| {
        tracing::error!(error = %err, "invalid HMAC secret length for Razorpay verification");
        AppError::Internal
    })?;
    mac.update(message);
    let expected_bytes: [u8; 32] = mac.finalize().into_bytes().into();
    Ok(bool::from(provided_bytes.as_slice().ct_eq(&expected_bytes)))
}

pub struct UnconfiguredPaymentGateway;

#[async_trait]
impl PaymentGateway for UnconfiguredPaymentGateway {
    fn public_key_id(&self) -> Option<&str> {
        None
    }

    async fn create_order(
        &self,
        _req: CreateGatewayOrderRequest,
    ) -> Result<GatewayOrderCreated, AppError> {
        Err(AppError::ServiceUnavailable {
            message: "Razorpay payment gateway is not configured.".to_owned(),
        })
    }

    async fn fetch_payment(
        &self,
        _razorpay_payment_id: &str,
    ) -> Result<GatewayPaymentInfo, AppError> {
        Err(AppError::ServiceUnavailable {
            message: "Razorpay payment gateway is not configured.".to_owned(),
        })
    }

    async fn fetch_order_payments(
        &self,
        _razorpay_order_id: &str,
    ) -> Result<Vec<GatewayPaymentInfo>, AppError> {
        Ok(Vec::new())
    }

    async fn fetch_payment_refunds(
        &self,
        _razorpay_payment_id: &str,
    ) -> Result<Vec<GatewayRefundInfo>, AppError> {
        Ok(Vec::new())
    }

    async fn create_refund(
        &self,
        _req: CreateGatewayRefundRequest,
    ) -> Result<GatewayRefundCreated, AppError> {
        Err(AppError::ServiceUnavailable {
            message: "Razorpay payment gateway is not configured.".to_owned(),
        })
    }

    fn verify_checkout_signature(
        &self,
        _razorpay_order_id: &str,
        _razorpay_payment_id: &str,
        _signature_hex: &str,
    ) -> Result<bool, AppError> {
        Ok(false)
    }

    fn verify_webhook_signature(
        &self,
        _raw_body: &[u8],
        _signature_hex: &str,
    ) -> Result<bool, AppError> {
        Ok(false)
    }
}

pub struct RazorpayHttpGateway {
    client: reqwest::Client,
    base_url: String,
    key_id: String,
    key_secret: String,
    webhook_secret: String,
}

#[derive(Serialize)]
struct RzpCreateOrderBody<'a> {
    amount: i64,
    currency: &'a str,
    receipt: &'a str,
    payment_capture: u8,
    notes: serde_json::Value,
}

#[derive(Deserialize)]
struct RzpOrderResponse {
    id: String,
}

#[derive(Deserialize)]
struct RzpPaymentResponse {
    id: String,
    order_id: Option<String>,
    amount: i64,
    currency: String,
    status: String,
    method: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct RzpCollection<T> {
    items: Vec<T>,
}

#[derive(Serialize)]
struct RzpCreateRefundBody<'a> {
    amount: i64,
    receipt: &'a str,
    notes: serde_json::Value,
}

#[derive(Deserialize)]
struct RzpRefundResponse {
    id: String,
    amount: i64,
    status: String,
    notes: Option<serde_json::Value>,
}

impl RazorpayHttpGateway {
    pub fn new(
        key_id: String,
        key_secret: String,
        webhook_secret: String,
    ) -> Result<Self, AppError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "failed to build Razorpay HTTP client");
                AppError::Internal
            })?;

        Ok(Self {
            client,
            base_url: "https://api.razorpay.com/v1".to_owned(),
            key_id,
            key_secret,
            webhook_secret,
        })
    }

    fn map_payment(item: RzpPaymentResponse) -> GatewayPaymentInfo {
        GatewayPaymentInfo {
            razorpay_payment_id: item.id,
            razorpay_order_id: item.order_id.unwrap_or_default(),
            amount_paise: item.amount,
            currency: item.currency,
            status: item.status,
            method: item.method.unwrap_or_default(),
            error_description: item.error_description,
        }
    }
}

#[async_trait]
impl PaymentGateway for RazorpayHttpGateway {
    fn public_key_id(&self) -> Option<&str> {
        Some(&self.key_id)
    }

    async fn create_order(
        &self,
        req: CreateGatewayOrderRequest,
    ) -> Result<GatewayOrderCreated, AppError> {
        let body = RzpCreateOrderBody {
            amount: req.amount_paise,
            currency: &req.currency,
            receipt: &req.receipt,
            payment_capture: 1,
            notes: serde_json::json!({
                "internal_order_id": req.internal_order_id,
                "receipt": req.receipt
            }),
        };

        let resp = self
            .client
            .post(format!("{}/orders", self.base_url))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .json(&body)
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Razorpay order creation request failed");
                AppError::ServiceUnavailable {
                    message: "Unable to reach Razorpay payment gateway.".to_owned(),
                }
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            tracing::error!(%status, "Razorpay rejected order creation");
            return Err(AppError::ServiceUnavailable {
                message: "Razorpay payment gateway rejected order creation.".to_owned(),
            });
        }

        let created: RzpOrderResponse = resp.json().await.map_err(|err| {
            tracing::error!(error = %err, "invalid Razorpay order response payload");
            AppError::ServiceUnavailable {
                message: "Invalid response from Razorpay payment gateway.".to_owned(),
            }
        })?;

        Ok(GatewayOrderCreated {
            razorpay_order_id: created.id,
        })
    }

    async fn fetch_payment(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<GatewayPaymentInfo, AppError> {
        let resp = self
            .client
            .get(format!("{}/payments/{razorpay_payment_id}", self.base_url))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Razorpay fetch_payment failed");
                AppError::ServiceUnavailable {
                    message: "Unable to verify payment with Razorpay.".to_owned(),
                }
            })?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Err(AppError::not_found("Payment record not found."));
        }
        if !resp.status().is_success() {
            let status = resp.status();
            tracing::error!(%status, "Razorpay fetch_payment returned non-2xx");
            return Err(AppError::ServiceUnavailable {
                message: "Razorpay payment lookup failed.".to_owned(),
            });
        }

        let parsed: RzpPaymentResponse = resp.json().await.map_err(|err| {
            tracing::error!(error = %err, "invalid Razorpay fetch_payment payload");
            AppError::ServiceUnavailable {
                message: "Invalid payment lookup response from Razorpay.".to_owned(),
            }
        })?;

        Ok(Self::map_payment(parsed))
    }

    async fn fetch_order_payments(
        &self,
        razorpay_order_id: &str,
    ) -> Result<Vec<GatewayPaymentInfo>, AppError> {
        let resp = self
            .client
            .get(format!(
                "{}/orders/{razorpay_order_id}/payments",
                self.base_url
            ))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Razorpay fetch_order_payments failed");
                AppError::ServiceUnavailable {
                    message: "Unable to reach Razorpay payment gateway.".to_owned(),
                }
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            tracing::error!(%status, "Razorpay fetch_order_payments returned non-2xx");
            return Err(AppError::ServiceUnavailable {
                message: "Razorpay order payments lookup failed.".to_owned(),
            });
        }

        let parsed: RzpCollection<RzpPaymentResponse> = resp.json().await.map_err(|err| {
            tracing::error!(error = %err, "invalid Razorpay order payments payload");
            AppError::ServiceUnavailable {
                message: "Invalid order payments response from Razorpay.".to_owned(),
            }
        })?;

        Ok(parsed.items.into_iter().map(Self::map_payment).collect())
    }

    async fn fetch_payment_refunds(
        &self,
        razorpay_payment_id: &str,
    ) -> Result<Vec<GatewayRefundInfo>, AppError> {
        let resp = self
            .client
            .get(format!(
                "{}/payments/{razorpay_payment_id}/refunds",
                self.base_url
            ))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Razorpay fetch_payment_refunds failed");
                AppError::ServiceUnavailable {
                    message: "Unable to reach Razorpay payment gateway.".to_owned(),
                }
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            tracing::error!(%status, "Razorpay fetch_payment_refunds returned non-2xx");
            return Err(AppError::ServiceUnavailable {
                message: "Razorpay refunds lookup failed.".to_owned(),
            });
        }

        let parsed: RzpCollection<RzpRefundResponse> = resp.json().await.map_err(|err| {
            tracing::error!(error = %err, "invalid Razorpay refunds payload");
            AppError::ServiceUnavailable {
                message: "Invalid refunds response from Razorpay.".to_owned(),
            }
        })?;

        Ok(parsed
            .items
            .into_iter()
            .map(|r| GatewayRefundInfo {
                razorpay_refund_id: r.id,
                amount_paise: r.amount,
                status: r.status,
                internal_refund_key: r
                    .notes
                    .as_ref()
                    .and_then(|n| n.get("internal_refund_key"))
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned),
            })
            .collect())
    }

    async fn create_refund(
        &self,
        req: CreateGatewayRefundRequest,
    ) -> Result<GatewayRefundCreated, AppError> {
        let body = RzpCreateRefundBody {
            amount: req.amount_paise,
            receipt: &req.internal_refund_key,
            notes: serde_json::json!({
                "internal_refund_key": req.internal_refund_key,
                "reason": req.reason
            }),
        };

        let resp = self
            .client
            .post(format!(
                "{}/payments/{}/refund",
                self.base_url, req.razorpay_payment_id
            ))
            .basic_auth(&self.key_id, Some(&self.key_secret))
            .json(&body)
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Razorpay refund creation request failed");
                AppError::ServiceUnavailable {
                    message: "Unable to initiate Razorpay refund.".to_owned(),
                }
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            tracing::error!(%status, "Razorpay rejected refund creation");
            return Err(AppError::ServiceUnavailable {
                message: "Razorpay gateway rejected refund creation.".to_owned(),
            });
        }

        let created: RzpRefundResponse = resp.json().await.map_err(|err| {
            tracing::error!(error = %err, "invalid Razorpay refund response payload");
            AppError::ServiceUnavailable {
                message: "Invalid refund response from Razorpay.".to_owned(),
            }
        })?;

        Ok(GatewayRefundCreated {
            razorpay_refund_id: created.id,
            status: created.status,
        })
    }

    fn verify_checkout_signature(
        &self,
        razorpay_order_id: &str,
        razorpay_payment_id: &str,
        signature_hex: &str,
    ) -> Result<bool, AppError> {
        let payload = format!("{razorpay_order_id}|{razorpay_payment_id}");
        verify_hmac_sha256_hex(
            self.key_secret.as_bytes(),
            payload.as_bytes(),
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
