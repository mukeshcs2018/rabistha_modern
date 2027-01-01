use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ShippingSettingsDto {
    pub origin_pincode: String,
    pub origin_label: String,
    pub volumetric_divisor: i32,
    pub free_shipping_enabled: bool,
    pub free_shipping_threshold_paise: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ShippingZoneDto {
    pub id: Uuid,
    pub zone_code: String,
    pub zone_name: String,
    pub base_500g_paise: i64,
    pub extra_500g_paise: i64,
    pub free_shipping_threshold_paise: Option<i64>,
    pub min_delivery_days: i32,
    pub max_delivery_days: i32,
    pub is_active: bool,
    pub sort_order: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PincodeRuleDto {
    pub pincode: String,
    pub city: String,
    pub state: String,
    pub zone_id: Uuid,
    pub zone_code: String,
    pub zone_name: String,
    pub is_serviceable: bool,
    pub blocked_reason: String,
    pub base_500g_override_paise: Option<i64>,
    pub extra_500g_override_paise: Option<i64>,
    pub delivery_days_override_min: Option<i32>,
    pub delivery_days_override_max: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ShippingQuotePayload {
    pub pincode: String,
    pub variant_id: Option<Uuid>,
    pub quantity: Option<i32>,
    pub is_custom_size: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ShippingQuoteResponse {
    pub serviceable: bool,
    pub pincode: String,
    pub city: Option<String>,
    pub state: Option<String>,
    pub zone_code: Option<String>,
    pub zone_name: Option<String>,
    pub origin_pincode: String,
    pub subtotal_paise: i64,
    pub actual_weight_grams: i64,
    pub volumetric_weight_grams: i64,
    pub billable_weight_grams: i64,
    pub slabs_500g: i64,
    pub standard_rate_paise: i64,
    pub shipping_paise: i64,
    pub is_free_shipping: bool,
    pub free_shipping_threshold_paise: Option<i64>,
    pub free_shipping_remaining_paise: Option<i64>,
    pub delivery_days_min: Option<i32>,
    pub delivery_days_max: Option<i32>,
    pub custom_tailoring_days_min: Option<i32>,
    pub custom_tailoring_days_max: Option<i32>,
    pub message: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminShippingQuery {
    pub q: Option<String>,
    pub zone_id: Option<Uuid>,
    pub serviceable: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminShippingOverviewResponse {
    pub settings: ShippingSettingsDto,
    pub zones: Vec<ShippingZoneDto>,
    pub pincodes: Vec<PincodeRuleDto>,
    pub total_pincodes: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShippingSettingsPayload {
    pub origin_pincode: Option<String>,
    pub origin_label: Option<String>,
    pub volumetric_divisor: Option<i32>,
    pub free_shipping_enabled: Option<bool>,
    pub free_shipping_threshold_paise: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ShippingSettingsResponse {
    pub settings: ShippingSettingsDto,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShippingZonePayload {
    pub zone_code: String,
    pub zone_name: String,
    pub base_500g_paise: i64,
    pub extra_500g_paise: i64,
    pub free_shipping_threshold_paise: Option<i64>,
    pub min_delivery_days: i32,
    pub max_delivery_days: i32,
    pub is_active: Option<bool>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShippingZonePayload {
    pub zone_name: Option<String>,
    pub base_500g_paise: Option<i64>,
    pub extra_500g_paise: Option<i64>,
    pub free_shipping_threshold_paise: Option<i64>,
    pub clear_free_shipping_threshold: Option<bool>,
    pub min_delivery_days: Option<i32>,
    pub max_delivery_days: Option<i32>,
    pub is_active: Option<bool>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ShippingZoneResponse {
    pub zone: ShippingZoneDto,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPincodePayload {
    pub city: Option<String>,
    pub state: Option<String>,
    pub zone_id: Uuid,
    pub is_serviceable: Option<bool>,
    pub blocked_reason: Option<String>,
    pub base_500g_override_paise: Option<i64>,
    pub extra_500g_override_paise: Option<i64>,
    pub delivery_days_override_min: Option<i32>,
    pub delivery_days_override_max: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkPincodeEntry {
    pub pincode: String,
    pub city: Option<String>,
    pub state: Option<String>,
    pub zone_id: Uuid,
    pub is_serviceable: Option<bool>,
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkUpsertPincodesPayload {
    pub entries: Vec<BulkPincodeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PincodeRuleResponse {
    pub pincode: PincodeRuleDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BulkUpsertPincodesResponse {
    pub imported_count: usize,
}
