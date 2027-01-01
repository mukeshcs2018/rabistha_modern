use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct VerifyPaymentPayload {
    pub order_id: Uuid,
    pub razorpay_order_id: String,
    pub razorpay_payment_id: String,
    pub razorpay_signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PaymentVerificationResponse {
    pub order_id: Uuid,
    pub order_number: String,
    pub order_status: String,
    pub payment_status: String,
    pub confirming: bool,
    pub invoice_number: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WebhookAckResponse {
    pub accepted: bool,
    pub duplicate: bool,
    pub event_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderPaymentDto {
    pub id: Uuid,
    pub razorpay_order_id: String,
    pub razorpay_payment_id: Option<String>,
    pub amount_paise: i64,
    pub status: String,
    pub method: String,
    pub signature_verified: bool,
    pub failure_reason: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub captured_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderRefundDto {
    pub id: Uuid,
    pub internal_refund_key: String,
    pub razorpay_refund_id: Option<String>,
    pub amount_paise: i64,
    pub reason: String,
    pub status: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub processed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RazorpayCheckoutLaunchDto {
    pub key_id: String,
    pub razorpay_order_id: String,
    pub amount_paise: i64,
    pub currency: String,
    pub order_number: String,
    pub prefill_name: String,
    pub prefill_email: String,
    pub prefill_contact: String,
}
