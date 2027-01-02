use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::modules::orders::dto::OrderCreditNoteDto;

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
pub struct RefundLineItemDto {
    pub order_item_id: Uuid,
    pub sku: String,
    pub product_title: String,
    pub quantity: i32,
    pub restock_qty: i32,
    pub taxable_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub amount_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderRefundDto {
    pub id: Uuid,
    pub internal_refund_key: String,
    pub razorpay_refund_id: Option<String>,
    pub amount_paise: i64,
    pub shipping_refund_paise: i64,
    pub reason: String,
    pub status: String,
    pub failure_reason: String,
    pub restock_items: bool,
    #[serde(default)]
    pub line_items: Vec<RefundLineItemDto>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub processed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AdminRefundItemInput {
    pub order_item_id: Uuid,
    pub quantity: i32,
    #[serde(default)]
    pub restock: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateAdminRefundPayload {
    pub reason: String,
    #[serde(default)]
    pub items: Vec<AdminRefundItemInput>,
    #[serde(default)]
    pub shipping_refund_paise: i64,
    pub custom_amount_paise: Option<i64>,
    #[serde(default)]
    pub restock_items: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminRefundResponse {
    pub refund: OrderRefundDto,
    pub credit_note: Option<OrderCreditNoteDto>,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct AdminWebhookEventsQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminWebhookEventDto {
    pub id: Uuid,
    pub provider: String,
    pub event_id: String,
    pub event_type: String,
    pub status: String,
    pub error_message: String,
    pub attempts: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub received_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub last_attempt_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub processed_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminWebhookEventsResponse {
    pub items: Vec<AdminWebhookEventDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminWebhookRetryResponse {
    pub event: AdminWebhookEventDto,
    pub message: String,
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
