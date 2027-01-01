use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::{auth::dto::ClientTypeDto, media::dto::PublicMediaDto};

pub const XL_MAX_BUST_IN: f64 = 42.0;
pub const XL_MAX_WAIST_IN: f64 = 36.0;
pub const XL_MAX_HIP_IN: f64 = 45.0;
pub const CUSTOM_SURCHARGE_PERCENT: i64 = 15;
pub const CUSTOM_LEAD_TIME_MIN_DAYS: i32 = 5;
pub const CUSTOM_LEAD_TIME_MAX_DAYS: i32 = 7;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq)]
pub struct CustomMeasurementsDto {
    pub bust_in: f64,
    pub waist_in: f64,
    pub hip_in: f64,
    pub shoulder_in: f64,
    pub sleeve_length_in: f64,
    pub top_length_in: f64,
    pub bottom_length_in: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CartItemDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_slug: String,
    pub product_title: String,
    pub category_name: String,
    pub variant_id: Uuid,
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_label: String,
    pub is_custom_size: bool,
    pub is_above_xl: bool,
    pub measurements: Option<CustomMeasurementsDto>,
    pub custom_note: String,
    pub custom_lead_time_notice: Option<String>,
    pub quantity: i32,
    pub base_unit_price_paise: i64,
    pub custom_surcharge_paise: i64,
    pub unit_price_paise: i64,
    pub mrp_paise: i64,
    pub compare_at_price_paise: Option<i64>,
    pub line_total_paise: i64,
    pub available_qty: Option<i32>,
    pub is_available: bool,
    pub unavailable_reason: Option<String>,
    pub ambiguous_gst_band: bool,
    pub image: Option<PublicMediaDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CartDto {
    pub id: Option<Uuid>,
    pub items: Vec<CartItemDto>,
    pub item_count: i32,
    pub subtotal_paise: i64,
    pub has_custom_items: bool,
    pub has_unavailable_items: bool,
    pub has_ambiguous_gst_items: bool,
    pub custom_lead_time_days_min: i32,
    pub custom_lead_time_days_max: i32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CartResponse {
    pub cart: CartDto,
    pub guest_cart_token: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddCartItemPayload {
    pub variant_id: Uuid,
    pub quantity: Option<i32>,
    pub is_custom_size: Option<bool>,
    pub measurements: Option<CustomMeasurementsDto>,
    pub custom_note: Option<String>,
    pub client_type: Option<ClientTypeDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCartItemPayload {
    pub quantity: Option<i32>,
    pub measurements: Option<CustomMeasurementsDto>,
    pub custom_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CustomerMeasurementProfileDto {
    pub id: Uuid,
    pub label: String,
    pub bust_in: f64,
    pub waist_in: f64,
    pub hip_in: f64,
    pub shoulder_in: f64,
    pub sleeve_length_in: f64,
    pub top_length_in: f64,
    pub bottom_length_in: f64,
    pub is_above_xl: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateMeasurementProfilePayload {
    pub label: String,
    pub measurements: CustomMeasurementsDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MeasurementProfilesListResponse {
    pub profiles: Vec<CustomerMeasurementProfileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MeasurementProfileResponse {
    pub profile: CustomerMeasurementProfileDto,
}
