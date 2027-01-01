use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShippingTaxModeDto {
    Exempt,
    #[serde(rename = "flat_5")]
    Flat5,
    #[serde(rename = "flat_18")]
    Flat18,
    MatchHighestGarment,
}

impl ShippingTaxModeDto {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exempt => "exempt",
            Self::Flat5 => "flat_5",
            Self::Flat18 => "flat_18",
            Self::MatchHighestGarment => "match_highest_garment",
        }
    }

    #[must_use]
    pub fn parse_db(raw: &str) -> Option<Self> {
        match raw {
            "exempt" => Some(Self::Exempt),
            "flat_5" => Some(Self::Flat5),
            "flat_18" => Some(Self::Flat18),
            "match_highest_garment" => Some(Self::MatchHighestGarment),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CustomWorkTaxModeDto {
    IncludedInGarment,
    #[serde(rename = "separate_18")]
    Separate18,
}

impl CustomWorkTaxModeDto {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IncludedInGarment => "included_in_garment",
            Self::Separate18 => "separate_18",
        }
    }

    #[must_use]
    pub fn parse_db(raw: &str) -> Option<Self> {
        match raw {
            "included_in_garment" => Some(Self::IncludedInGarment),
            "separate_18" => Some(Self::Separate18),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SupplyTypeDto {
    IntraState,
    InterState,
    PendingDestination,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IndianStateCodeDto {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StoreTaxSettingsDto {
    pub legal_name: String,
    pub gstin: Option<String>,
    pub registered_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub default_hsn_code: String,
    pub invoice_prefix: String,
    pub shipping_tax_mode: ShippingTaxModeDto,
    pub custom_work_tax_mode: CustomWorkTaxModeDto,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxRuleDto {
    pub id: Uuid,
    pub rule_code: String,
    pub title: String,
    pub hsn_code: String,
    pub threshold_taxable_paise: i64,
    pub lower_rate_bps: i32,
    pub upper_rate_bps: i32,
    pub ambiguous_inclusive_min_paise: Option<i64>,
    pub ambiguous_inclusive_max_paise: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub effective_from: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub effective_to: Option<OffsetDateTime>,
    pub is_active: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminTaxOverviewResponse {
    pub settings: StoreTaxSettingsDto,
    pub rules: Vec<TaxRuleDto>,
    pub indian_states: Vec<IndianStateCodeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxSettingsResponse {
    pub settings: StoreTaxSettingsDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxRuleResponse {
    pub rule: TaxRuleDto,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateTaxSettingsPayload {
    pub legal_name: String,
    #[serde(default)]
    pub gstin: Option<String>,
    pub registered_address: String,
    pub seller_state_code: String,
    pub default_hsn_code: String,
    pub invoice_prefix: String,
    pub shipping_tax_mode: ShippingTaxModeDto,
    pub custom_work_tax_mode: CustomWorkTaxModeDto,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateTaxRulePayload {
    pub rule_code: String,
    pub title: String,
    pub hsn_code: String,
    pub threshold_taxable_paise: i64,
    pub lower_rate_bps: i32,
    pub upper_rate_bps: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub effective_from: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub effective_to: Option<OffsetDateTime>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateTaxRulePayload {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub hsn_code: Option<String>,
    #[serde(default)]
    pub threshold_taxable_paise: Option<i64>,
    #[serde(default)]
    pub lower_rate_bps: Option<i32>,
    #[serde(default)]
    pub upper_rate_bps: Option<i32>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub effective_from: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub effective_to: Option<OffsetDateTime>,
    #[serde(default)]
    pub clear_effective_to: Option<bool>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct TaxPreviewPayload {
    #[serde(default)]
    pub pincode: Option<String>,
    #[serde(default)]
    pub destination_state: Option<String>,
    #[serde(default)]
    pub variant_id: Option<Uuid>,
    #[serde(default)]
    pub quantity: Option<i32>,
    #[serde(default)]
    pub is_custom_size: Option<bool>,
    #[serde(default)]
    pub per_piece_discount_paise: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxLineBreakdownDto {
    pub title: String,
    pub sku: String,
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
    pub surcharge_separate_taxable_paise: i64,
    pub surcharge_separate_gst_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxPreviewResponse {
    pub supply_type: SupplyTypeDto,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub destination_state_name: Option<String>,
    pub destination_state_code: Option<String>,
    pub destination_pincode: Option<String>,
    pub shipping_serviceable: Option<bool>,
    pub rule_code: String,
    pub shipping_tax_mode: ShippingTaxModeDto,
    pub custom_work_tax_mode: CustomWorkTaxModeDto,
    pub lines: Vec<TaxLineBreakdownDto>,
    pub garments_inclusive_paise: i64,
    pub shipping_paise: i64,
    pub shipping_taxable_paise: i64,
    pub shipping_gst_paise: i64,
    pub total_taxable_paise: i64,
    pub total_cgst_paise: i64,
    pub total_sgst_paise: i64,
    pub total_igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub message: String,
}
