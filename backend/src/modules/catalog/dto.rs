use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::modules::media::dto::{ProductMediaDto, PublicMediaDto};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
pub enum SizeCodeDto {
    #[serde(rename = "XS")]
    Xs,
    #[serde(rename = "S")]
    S,
    #[serde(rename = "M")]
    M,
    #[serde(rename = "L")]
    L,
    #[serde(rename = "XL")]
    Xl,
    #[serde(rename = "XXL")]
    Xxl,
    #[serde(rename = "FREE")]
    Free,
}

impl SizeCodeDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Xs => "XS",
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::Xl => "XL",
            Self::Xxl => "XXL",
            Self::Free => "FREE",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "XS" => Some(Self::Xs),
            "S" => Some(Self::S),
            "M" => Some(Self::M),
            "L" => Some(Self::L),
            "XL" => Some(Self::Xl),
            "XXL" => Some(Self::Xxl),
            "FREE" => Some(Self::Free),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProductStatusDto {
    Draft,
    Published,
    Archived,
}

impl ProductStatusDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
            Self::Archived => "archived",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "draft" => Some(Self::Draft),
            "published" => Some(Self::Published),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProductSortDto {
    #[default]
    Featured,
    Newest,
    PriceAsc,
    PriceDesc,
}

impl ProductSortDto {
    #[must_use]
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::Featured => "featured",
            Self::Newest => "newest",
            Self::PriceAsc => "price_asc",
            Self::PriceDesc => "price_desc",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoryDto {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub sort_order: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoriesListResponse {
    pub categories: Vec<CategoryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoryResponse {
    pub category: CategoryDto,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCategoryPayload {
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCategoryPayload {
    pub slug: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ColorSwatchDto {
    pub color_name: String,
    pub color_hex: String,
    pub in_stock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicVariantDto {
    pub id: Uuid,
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_code: SizeCodeDto,
    pub price_paise: i64,
    pub mrp_paise: i64,
    pub compare_at_price_paise: Option<i64>,
    pub available_qty: i32,
    pub in_stock: bool,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicProductSummaryDto {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub category_slug: String,
    pub category_name: String,
    pub fabric: String,
    pub allow_custom_size: bool,
    pub is_featured: bool,
    pub min_price_paise: i64,
    pub mrp_paise: i64,
    pub compare_at_price_paise: Option<i64>,
    pub colors: Vec<ColorSwatchDto>,
    pub available_sizes: Vec<SizeCodeDto>,
    pub in_stock: bool,
    pub primary_image: Option<PublicMediaDto>,
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicProductsListResponse {
    pub products: Vec<PublicProductSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicProductDetailDto {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub category: CategoryDto,
    pub fabric: String,
    pub embroidery: String,
    pub allow_custom_size: bool,
    pub is_featured: bool,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub care_instructions: String,
    pub country_of_origin: String,
    pub manufacturer_details: String,
    pub consumer_care_contact: String,
    pub manufacture_month_year: String,
    pub hsn_code: String,
    pub colors: Vec<ColorSwatchDto>,
    pub variants: Vec<PublicVariantDto>,
    pub media: Vec<PublicMediaDto>,
    #[serde(with = "time::serde::rfc3339")]
    pub published_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicProductLookupResponse {
    pub product: Option<PublicProductDetailDto>,
    pub redirect_to_slug: Option<String>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicProductsListQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub category: Option<String>,
    pub color: Option<String>,
    pub size: Option<SizeCodeDto>,
    pub q: Option<String>,
    pub featured: Option<bool>,
    pub sort: Option<ProductSortDto>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminProductsListQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub status: Option<ProductStatusDto>,
    pub category_id: Option<Uuid>,
    pub q: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ComplianceCheckDto {
    pub publishable: bool,
    pub missing_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminVariantDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_code: SizeCodeDto,
    pub price_paise: i64,
    pub mrp_paise: i64,
    pub compare_at_price_paise: Option<i64>,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub available_qty: i32,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub is_active: bool,
    pub sort_order: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PriceHistoryPointDto {
    pub id: Uuid,
    pub price_paise: i64,
    pub recorded_by: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub recorded_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminProductSummaryDto {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub status: ProductStatusDto,
    pub is_featured: bool,
    pub allow_custom_size: bool,
    pub active_variant_count: i64,
    pub ready_media_count: i64,
    pub min_price_paise: Option<i64>,
    pub compliance: ComplianceCheckDto,
    #[serde(with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminProductsListResponse {
    pub products: Vec<AdminProductSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminProductDetailDto {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub category: CategoryDto,
    pub fabric: String,
    pub embroidery: String,
    pub allow_custom_size: bool,
    pub is_featured: bool,
    pub status: ProductStatusDto,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub care_instructions: String,
    pub country_of_origin: String,
    pub manufacturer_details: String,
    pub consumer_care_contact: String,
    pub manufacture_month_year: String,
    pub hsn_code: String,
    pub compliance: ComplianceCheckDto,
    pub variants: Vec<AdminVariantDto>,
    pub media: Vec<ProductMediaDto>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminProductDetailResponse {
    pub product: AdminProductDetailDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminVariantResponse {
    pub variant: AdminVariantDto,
    pub price_history: Vec<PriceHistoryPointDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateProductPayload {
    pub category_id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub fabric: Option<String>,
    pub embroidery: Option<String>,
    pub allow_custom_size: Option<bool>,
    pub is_featured: Option<bool>,
    pub generic_name: Option<String>,
    pub net_quantity: Option<i16>,
    pub material: Option<String>,
    pub care_instructions: Option<String>,
    pub country_of_origin: Option<String>,
    pub manufacturer_details: Option<String>,
    pub consumer_care_contact: Option<String>,
    pub manufacture_month_year: Option<String>,
    pub hsn_code: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductPayload {
    pub category_id: Option<Uuid>,
    pub slug: Option<String>,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub fabric: Option<String>,
    pub embroidery: Option<String>,
    pub allow_custom_size: Option<bool>,
    pub is_featured: Option<bool>,
    pub status: Option<ProductStatusDto>,
    pub generic_name: Option<String>,
    pub net_quantity: Option<i16>,
    pub material: Option<String>,
    pub care_instructions: Option<String>,
    pub country_of_origin: Option<String>,
    pub manufacturer_details: Option<String>,
    pub consumer_care_contact: Option<String>,
    pub manufacture_month_year: Option<String>,
    pub hsn_code: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateVariantPayload {
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_code: SizeCodeDto,
    pub price_paise: i64,
    pub mrp_paise: i64,
    pub stock_qty: i32,
    pub weight_grams: Option<i32>,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub is_active: Option<bool>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateVariantPayload {
    pub sku: Option<String>,
    pub color_name: Option<String>,
    pub color_hex: Option<String>,
    pub size_code: Option<SizeCodeDto>,
    pub price_paise: Option<i64>,
    pub mrp_paise: Option<i64>,
    pub stock_qty: Option<i32>,
    pub weight_grams: Option<i32>,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub is_active: Option<bool>,
    pub sort_order: Option<i32>,
}
