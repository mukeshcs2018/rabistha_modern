use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::media::dto::PublicMediaDto;

#[derive(Debug, Deserialize, ToSchema)]
pub struct PutWishlistPayload {
    pub preferred_variant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WishlistItemDto {
    pub product_id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub category_name: String,
    pub fabric: String,
    pub allow_custom_size: bool,
    pub preferred_variant_id: Option<Uuid>,
    pub preferred_color_name: Option<String>,
    pub preferred_color_hex: Option<String>,
    pub min_price_paise: i64,
    pub mrp_paise: i64,
    pub compare_at_price_paise: Option<i64>,
    pub in_stock: bool,
    pub primary_image: Option<PublicMediaDto>,
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WishlistListResponse {
    pub items: Vec<WishlistItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WishlistMutationResponse {
    pub saved: bool,
    pub product_id: Uuid,
    pub preferred_variant_id: Option<Uuid>,
}
