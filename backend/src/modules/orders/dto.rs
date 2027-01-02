use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::modules::{
    cart::dto::{CartDto, CustomMeasurementsDto},
    payments::dto::{OrderPaymentDto, OrderRefundDto, RazorpayCheckoutLaunchDto},
    returns::dto::ReturnRequestSummaryDto,
    shipping::dto::ShippingQuoteResponse,
    tax::dto::TaxPreviewResponse,
    users::dto::AddressDto,
};

#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct CheckoutSummaryQuery {
    pub address_id: Option<Uuid>,
    pub pincode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckoutSummaryResponse {
    pub addresses: Vec<AddressDto>,
    pub selected_address_id: Option<Uuid>,
    pub cart: CartDto,
    pub shipping: Option<ShippingQuoteResponse>,
    pub tax: Option<TaxPreviewResponse>,
    pub tax_blocked_reason: Option<String>,
    pub pending_order: Option<OrderSummaryDto>,
    pub razorpay_configured: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateCheckoutPayload {
    pub address_id: Uuid,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderSummaryDto {
    pub id: Uuid,
    pub order_number: String,
    pub status: String,
    pub currency: String,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_pincode: String,
    pub subtotal_paise: i64,
    pub shipping_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub item_count: i64,
    pub invoice_number: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub expires_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub paid_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderItemDto {
    pub id: Uuid,
    pub product_id: Option<Uuid>,
    pub variant_id: Option<Uuid>,
    pub product_title: String,
    pub product_slug: String,
    pub sku: String,
    pub color_name: String,
    pub size_code: String,
    pub hsn_code: String,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub quantity: i32,
    pub refunded_qty: i32,
    pub restocked_qty: i32,
    #[serde(default)]
    pub active_return_qty: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<CustomMeasurementsDto>,
    pub custom_note: String,
    pub unit_inclusive_paise: i64,
    pub line_inclusive_paise: i64,
    pub taxable_value_paise: i64,
    pub gst_rate_bps: i32,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InvoiceLineItemSnapshotDto {
    pub sku: String,
    pub title: String,
    pub hsn_code: String,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub unit_inclusive_paise: i64,
    pub line_inclusive_paise: i64,
    pub taxable_value_paise: i64,
    pub gst_rate_bps: i32,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderInvoiceDto {
    pub id: Uuid,
    pub invoice_number: String,
    pub fy_code: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub issued_at: OffsetDateTime,
    pub seller_legal_name: String,
    pub seller_gstin: Option<String>,
    pub seller_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub buyer_name: String,
    pub delivery_address_text: String,
    pub place_of_supply_code: String,
    pub supply_type: String,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    #[serde(default)]
    pub line_items: Vec<InvoiceLineItemSnapshotDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderCreditNoteDto {
    pub id: Uuid,
    pub refund_id: Uuid,
    pub invoice_id: Uuid,
    pub credit_note_number: String,
    pub fy_code: String,
    pub reason: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub issued_at: OffsetDateTime,
    pub seller_legal_name: String,
    pub seller_gstin: Option<String>,
    pub seller_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub buyer_name: String,
    pub delivery_address_text: String,
    pub place_of_supply_code: String,
    pub supply_type: String,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    #[serde(default)]
    pub line_items: Vec<InvoiceLineItemSnapshotDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderDetailDto {
    pub id: Uuid,
    pub order_number: String,
    pub status: String,
    pub currency: String,
    pub shipping_recipient_name: String,
    pub shipping_phone: String,
    pub shipping_line1: String,
    pub shipping_line2: Option<String>,
    pub shipping_landmark: Option<String>,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_state_code: String,
    pub shipping_pincode: String,
    pub supply_type: String,
    pub shipping_zone_name: String,
    pub origin_pincode: String,
    pub delivery_days_min: i32,
    pub delivery_days_max: i32,
    pub has_custom_items: bool,
    pub custom_tailoring_days_min: Option<i32>,
    pub custom_tailoring_days_max: Option<i32>,
    pub subtotal_paise: i64,
    pub discount_paise: i64,
    pub shipping_paise: i64,
    pub shipping_taxable_paise: i64,
    pub shipping_gst_paise: i64,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub tracking_carrier: String,
    pub tracking_number: String,
    pub tracking_url: String,
    pub cancel_reason: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub expires_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub paid_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub shipped_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub delivered_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub expired_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub cancelled_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
    pub items: Vec<OrderItemDto>,
    pub payments: Vec<OrderPaymentDto>,
    pub refunds: Vec<OrderRefundDto>,
    pub invoice: Option<OrderInvoiceDto>,
    #[serde(default)]
    pub credit_notes: Vec<OrderCreditNoteDto>,
    pub return_window_days: i32,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub return_eligible_until: Option<OffsetDateTime>,
    pub return_eligible_now: bool,
    #[serde(default)]
    pub returns: Vec<ReturnRequestSummaryDto>,
    pub razorpay_retry: Option<RazorpayCheckoutLaunchDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckoutInitResponse {
    pub reused: bool,
    pub order: OrderDetailDto,
    pub razorpay: RazorpayCheckoutLaunchDto,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct OrdersListQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrdersListResponse {
    pub items: Vec<OrderSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderResponse {
    pub order: OrderDetailDto,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct AdminOrdersQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub status: Option<String>,
    pub q: Option<String>,
    pub has_custom_items: Option<bool>,
    pub attention_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminOrderSummaryDto {
    pub id: Uuid,
    pub order_number: String,
    pub status: String,
    pub currency: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_email: String,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_pincode: String,
    pub subtotal_paise: i64,
    pub shipping_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub total_refunded_paise: i64,
    pub item_count: i64,
    pub has_custom_items: bool,
    pub has_failed_refund: bool,
    pub tracking_carrier: String,
    pub tracking_number: String,
    pub invoice_number: Option<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub paid_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub shipped_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminOrdersListResponse {
    pub items: Vec<AdminOrderSummaryDto>,
    pub next_cursor: Option<String>,
    pub failed_refund_count: i64,
    pub failed_webhook_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminOrderCustomerDto {
    pub id: Uuid,
    pub full_name: String,
    pub email: String,
    pub is_blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminOrderDetailResponse {
    pub order: OrderDetailDto,
    pub customer: AdminOrderCustomerDto,
    pub captured_paise: i64,
    pub total_refunded_paise: i64,
    pub refundable_remaining_paise: i64,
    pub refundable_shipping_paise: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateOrderStatusPayload {
    pub target_status: String,
    pub tracking_carrier: Option<String>,
    pub tracking_number: Option<String>,
    pub tracking_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CancelPaidOrderPayload {
    pub reason: String,
    #[serde(default)]
    pub restock_items: bool,
}
