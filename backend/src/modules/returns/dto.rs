use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnSettingsDto {
    pub return_window_days: i32,
    pub max_photos_per_return: i16,
    pub private_storage_mode: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateReturnSettingsPayload {
    pub return_window_days: i32,
    pub max_photos_per_return: i16,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct PresignReturnPhotoPayload {
    pub order_id: Uuid,
    pub content_type: String,
    pub byte_size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PresignedReturnPhotoResponse {
    pub photo_id: Uuid,
    pub upload_url: String,
    pub required_headers: BTreeMap<String, String>,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UploadReturnPhotoResponse {
    pub photo_id: Uuid,
    pub content_type: String,
    pub byte_size: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ReturnItemInput {
    pub order_item_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateReturnRequestPayload {
    pub reason_category: String,
    pub customer_note: String,
    pub items: Vec<ReturnItemInput>,
    pub photo_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnPhotoDto {
    pub id: Uuid,
    pub content_type: String,
    pub byte_size: i64,
    pub view_path: String,
    pub signed_url: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnRequestItemDto {
    pub id: Uuid,
    pub order_item_id: Uuid,
    pub sku: String,
    pub product_title: String,
    pub color_name: String,
    pub size_code: String,
    pub is_custom_size: bool,
    pub quantity: i32,
    pub restock_qty: i32,
    pub unit_inclusive_paise: i64,
    pub line_total_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnRequestDto {
    pub id: Uuid,
    pub return_number: String,
    pub order_id: Uuid,
    pub order_number: String,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub reason_category: String,
    pub customer_note: String,
    pub admin_decision_reason: String,
    pub restock_items: bool,
    pub shipping_refund_paise: i64,
    pub refund_id: Option<Uuid>,
    pub credit_note_number: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub requested_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub decided_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub completed_at: Option<OffsetDateTime>,
    pub items: Vec<ReturnRequestItemDto>,
    pub photos: Vec<ReturnPhotoDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnRequestSummaryDto {
    pub id: Uuid,
    pub return_number: String,
    pub order_id: Uuid,
    pub order_number: String,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub reason_category: String,
    pub item_count: i64,
    pub photo_count: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub requested_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub decided_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CustomerReturnsListResponse {
    pub items: Vec<ReturnRequestSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnRequestResponse {
    pub return_request: ReturnRequestDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReturnSettingsResponse {
    pub settings: ReturnSettingsDto,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
pub struct AdminReturnsQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub status: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminReturnsListResponse {
    pub items: Vec<ReturnRequestSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AdminApproveReturnPayload {
    pub reason: String,
    #[serde(default)]
    pub restock_item_ids: Vec<Uuid>,
    #[serde(default)]
    pub shipping_refund_paise: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AdminRejectReturnPayload {
    pub reason: String,
}

/// Multipart documentation schema for OpenAPI upload endpoint.
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct UploadReturnPhotoForm {
    pub order_id: Uuid,
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}
