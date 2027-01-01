use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaStatusDto {
    Processing,
    Ready,
    Failed,
}

impl MediaStatusDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Processing => "processing",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "processing" => Some(Self::Processing),
            "ready" => Some(Self::Ready),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicMediaDto {
    pub id: Uuid,
    pub color_name: Option<String>,
    pub alt_text: String,
    pub is_primary: bool,
    pub sort_order: i32,
    pub width: i32,
    pub height: i32,
    pub sm_url: String,
    pub md_url: String,
    pub lg_url: String,
    pub og_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProductMediaDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub color_name: Option<String>,
    pub status: MediaStatusDto,
    pub error_message: String,
    pub alt_text: String,
    pub is_primary: bool,
    pub sort_order: i32,
    pub original_mime: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sm_url: Option<String>,
    pub md_url: Option<String>,
    pub lg_url: Option<String>,
    pub og_url: Option<String>,
    pub lg_bytes: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProductMediaResponse {
    pub media: ProductMediaDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProductMediaListResponse {
    pub media: Vec<ProductMediaDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeleteProductMediaResponse {
    pub deleted_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductMediaPayload {
    pub color_name: Option<String>,
    pub alt_text: Option<String>,
    pub is_primary: Option<bool>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReorderProductMediaPayload {
    pub ordered_ids: Vec<Uuid>,
}

#[derive(Debug, ToSchema)]
pub struct UploadProductMediaForm {
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
    pub color_name: Option<String>,
    pub alt_text: Option<String>,
    pub is_primary: Option<bool>,
    pub sort_order: Option<i32>,
}

#[must_use]
pub fn media_public_url(rel_path: &str) -> String {
    let trimmed = rel_path.trim_start_matches('/');
    format!("/media/{trimmed}")
}
