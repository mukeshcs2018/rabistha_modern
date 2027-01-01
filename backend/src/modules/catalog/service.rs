use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        admin::service::{decode_cursor, encode_cursor},
        auth::repo as auth_repo,
        catalog::{
            dto::{
                AdminProductDetailDto, AdminProductDetailResponse, AdminProductSummaryDto,
                AdminProductsListQuery, AdminProductsListResponse, AdminVariantDto,
                AdminVariantResponse, CategoriesListResponse, CategoryDto, CategoryResponse,
                ColorSwatchDto, ComplianceCheckDto, CreateCategoryPayload, CreateProductPayload,
                CreateVariantPayload, PriceHistoryPointDto, ProductSortDto, ProductStatusDto,
                PublicProductDetailDto, PublicProductLookupResponse, PublicProductSummaryDto,
                PublicProductsListQuery, PublicProductsListResponse, PublicVariantDto, SizeCodeDto,
                UpdateCategoryPayload, UpdateProductPayload, UpdateVariantPayload,
            },
            repo,
        },
        media::{dto::PublicMediaDto, repo as media_repo, service as media_service},
    },
    state::AppState,
};

pub const DEFAULT_PUBLIC_LIMIT: i64 = 12;
pub const MAX_PUBLIC_LIMIT: i64 = 48;
pub const DEFAULT_ADMIN_LIMIT: i64 = 20;
pub const MAX_ADMIN_LIMIT: i64 = 100;
pub const AMBIGUOUS_GST_MIN_PAISE: i64 = 262_501;
pub const AMBIGUOUS_GST_MAX_PAISE: i64 = 295_000;

fn push_err(fields: &mut ErrorFields, field: &str, msg: &str) {
    fields
        .entry(field.to_owned())
        .or_default()
        .push(msg.to_owned());
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    err.as_database_error().and_then(|e| e.code()).as_deref() == Some("23505")
}

#[must_use]
pub fn is_valid_slug(raw: &str, max_len: usize) -> bool {
    if raw.is_empty() || raw.len() > max_len {
        return false;
    }
    let bytes = raw.as_bytes();
    if bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
        return false;
    }
    let mut prev_hyphen = false;
    for &b in bytes {
        if b == b'-' {
            if prev_hyphen {
                return false;
            }
            prev_hyphen = true;
        } else if b.is_ascii_lowercase() || b.is_ascii_digit() {
            prev_hyphen = false;
        } else {
            return false;
        }
    }
    true
}

#[must_use]
pub fn is_valid_hex_color(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

#[must_use]
pub fn is_ambiguous_garment_price_paise(price_paise: i64) -> bool {
    let Some((min_amb, max_amb)) =
        crate::modules::tax::service::compute_ambiguous_inclusive_bounds(250_000, 500, 1800)
    else {
        return false;
    };
    (min_amb..=max_amb).contains(&price_paise)
}

#[derive(Debug, Clone, Copy)]
pub struct ProductComplianceInput<'a> {
    pub generic_name: &'a str,
    pub net_quantity: i16,
    pub material: &'a str,
    pub care_instructions: &'a str,
    pub country_of_origin: &'a str,
    pub manufacturer_details: &'a str,
    pub consumer_care_contact: &'a str,
    pub manufacture_month_year: &'a str,
    pub active_variant_count: i64,
}

#[must_use]
pub fn evaluate_product_compliance(input: ProductComplianceInput<'_>) -> ComplianceCheckDto {
    let mut missing = Vec::new();
    for (field, val) in [
        ("generic_name", input.generic_name),
        ("material", input.material),
        ("care_instructions", input.care_instructions),
        ("country_of_origin", input.country_of_origin),
        ("manufacturer_details", input.manufacturer_details),
        ("consumer_care_contact", input.consumer_care_contact),
        ("manufacture_month_year", input.manufacture_month_year),
    ] {
        if val.trim().is_empty() {
            missing.push(field.to_owned());
        }
    }
    if input.net_quantity < 1 {
        missing.push("net_quantity".to_owned());
    }
    if input.active_variant_count < 1 {
        missing.push("variants".to_owned());
    }
    ComplianceCheckDto {
        publishable: missing.is_empty(),
        missing_fields: missing,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PublicCursor {
    sort: ProductSortDto,
    featured: Option<bool>,
    published_at: Option<OffsetDateTime>,
    min_price_paise: Option<i64>,
    id: Uuid,
}

fn encode_public_cursor(cursor: &PublicCursor) -> String {
    let raw = match cursor.sort {
        ProductSortDto::Featured => format!(
            "featured:{}:{}:{}",
            u8::from(cursor.featured.unwrap_or(false)),
            cursor
                .published_at
                .map_or(0, OffsetDateTime::unix_timestamp_nanos),
            cursor.id
        ),
        ProductSortDto::Newest => format!(
            "newest:{}:{}",
            cursor
                .published_at
                .map_or(0, OffsetDateTime::unix_timestamp_nanos),
            cursor.id
        ),
        ProductSortDto::PriceAsc | ProductSortDto::PriceDesc => format!(
            "{}:{}:{}",
            cursor.sort.as_tag(),
            cursor.min_price_paise.unwrap_or(0),
            cursor.id
        ),
    };
    URL_SAFE_NO_PAD.encode(raw.as_bytes())
}

fn decode_public_cursor(
    raw: &str,
    expected_sort: ProductSortDto,
) -> Result<PublicCursor, AppError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(raw.trim().as_bytes())
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let parts: Vec<&str> = text.split(':').collect();
    if parts.first().copied() != Some(expected_sort.as_tag()) {
        return Err(AppError::bad_request(
            "Pagination cursor does not match sort order.",
        ));
    }

    match expected_sort {
        ProductSortDto::Featured if parts.len() == 4 => {
            let featured = match parts[1] {
                "1" => true,
                "0" => false,
                _ => return Err(AppError::bad_request("Invalid pagination cursor.")),
            };
            let nanos: i128 = parts[2]
                .parse()
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            let ts = OffsetDateTime::from_unix_timestamp_nanos(nanos)
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            let id = Uuid::parse_str(parts[3])
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            Ok(PublicCursor {
                sort: expected_sort,
                featured: Some(featured),
                published_at: Some(ts),
                min_price_paise: None,
                id,
            })
        }
        ProductSortDto::Newest if parts.len() == 3 => {
            let nanos: i128 = parts[1]
                .parse()
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            let ts = OffsetDateTime::from_unix_timestamp_nanos(nanos)
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            let id = Uuid::parse_str(parts[2])
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            Ok(PublicCursor {
                sort: expected_sort,
                featured: None,
                published_at: Some(ts),
                min_price_paise: None,
                id,
            })
        }
        ProductSortDto::PriceAsc | ProductSortDto::PriceDesc if parts.len() == 3 => {
            let min_price: i64 = parts[1]
                .parse()
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            let id = Uuid::parse_str(parts[2])
                .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
            Ok(PublicCursor {
                sort: expected_sort,
                featured: None,
                published_at: None,
                min_price_paise: Some(min_price),
                id,
            })
        }
        _ => Err(AppError::bad_request("Invalid pagination cursor.")),
    }
}

fn map_category(row: repo::CategoryRow) -> CategoryDto {
    CategoryDto {
        id: row.id,
        slug: row.slug,
        name: row.name,
        description: row.description,
        sort_order: row.sort_order,
        is_active: row.is_active,
    }
}

#[must_use]
pub fn compute_compare_at_price(price_paise: i64, prev_30d_lowest: Option<i64>) -> Option<i64> {
    prev_30d_lowest.filter(|&prior| prior > price_paise)
}

fn build_color_swatches(variants: &[repo::VariantRow]) -> Vec<ColorSwatchDto> {
    let mut ordered_keys: Vec<String> = Vec::new();
    let mut by_color: BTreeMap<String, ColorSwatchDto> = BTreeMap::new();

    for v in variants {
        let key = v.color_name.to_ascii_lowercase();
        let avail = (v.stock_qty - v.reserved_qty) > 0;
        if let Some(entry) = by_color.get_mut(&key) {
            entry.in_stock = entry.in_stock || avail;
        } else {
            ordered_keys.push(key.clone());
            by_color.insert(
                key,
                ColorSwatchDto {
                    color_name: v.color_name.clone(),
                    color_hex: v.color_hex.clone(),
                    in_stock: avail,
                },
            );
        }
    }

    ordered_keys
        .into_iter()
        .filter_map(|k| by_color.remove(&k))
        .collect()
}

fn map_public_variant(
    row: repo::VariantRow,
    prev_30d_map: &BTreeMap<Uuid, i64>,
) -> Result<PublicVariantDto, AppError> {
    let size_code = SizeCodeDto::from_db_str(&row.size_code).ok_or(AppError::Internal)?;
    let available_qty = (row.stock_qty - row.reserved_qty).max(0);
    let compare_at_price_paise =
        compute_compare_at_price(row.price_paise, prev_30d_map.get(&row.id).copied());

    Ok(PublicVariantDto {
        id: row.id,
        sku: row.sku,
        color_name: row.color_name,
        color_hex: row.color_hex,
        size_code,
        price_paise: row.price_paise,
        mrp_paise: row.mrp_paise,
        compare_at_price_paise,
        available_qty,
        in_stock: available_qty > 0,
        weight_grams: row.weight_grams,
        length_cm: row.length_cm,
        width_cm: row.width_cm,
        height_cm: row.height_cm,
        sort_order: row.sort_order,
    })
}

fn map_admin_variant(
    row: repo::VariantRow,
    prev_30d_map: &BTreeMap<Uuid, i64>,
) -> Result<AdminVariantDto, AppError> {
    let size_code = SizeCodeDto::from_db_str(&row.size_code).ok_or(AppError::Internal)?;
    let available_qty = (row.stock_qty - row.reserved_qty).max(0);
    let compare_at_price_paise =
        compute_compare_at_price(row.price_paise, prev_30d_map.get(&row.id).copied());

    Ok(AdminVariantDto {
        id: row.id,
        product_id: row.product_id,
        sku: row.sku,
        color_name: row.color_name,
        color_hex: row.color_hex,
        size_code,
        price_paise: row.price_paise,
        mrp_paise: row.mrp_paise,
        compare_at_price_paise,
        stock_qty: row.stock_qty,
        reserved_qty: row.reserved_qty,
        available_qty,
        weight_grams: row.weight_grams,
        length_cm: row.length_cm,
        width_cm: row.width_cm,
        height_cm: row.height_cm,
        is_active: row.is_active,
        sort_order: row.sort_order,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

pub async fn list_public_categories(state: &AppState) -> Result<CategoriesListResponse, AppError> {
    let rows = repo::list_categories(&state.db, true)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list public categories");
            AppError::Internal
        })?;

    Ok(CategoriesListResponse {
        categories: rows.into_iter().map(map_category).collect(),
    })
}

pub async fn list_admin_categories(state: &AppState) -> Result<CategoriesListResponse, AppError> {
    let rows = repo::list_categories(&state.db, false)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list admin categories");
            AppError::Internal
        })?;

    Ok(CategoriesListResponse {
        categories: rows.into_iter().map(map_category).collect(),
    })
}

pub async fn create_category(
    state: &AppState,
    actor_id: Uuid,
    payload: CreateCategoryPayload,
    meta: RequestMeta,
) -> Result<CategoryResponse, AppError> {
    let slug = payload.slug.trim().to_ascii_lowercase();
    let name = payload.name.trim().to_owned();
    let description = payload.description.unwrap_or_default().trim().to_owned();

    let mut fields = ErrorFields::new();
    if !is_valid_slug(&slug, 80) {
        push_err(
            &mut fields,
            "slug",
            "must be lowercase alphanumeric words separated by single hyphens (max 80 chars)",
        );
    }
    if name.is_empty() || name.chars().count() > 100 {
        push_err(&mut fields, "name", "must be between 1 and 100 characters");
    }
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin create_category tx");
        AppError::Internal
    })?;

    let row = repo::insert_category(
        &mut tx,
        &slug,
        &name,
        &description,
        payload.sort_order.unwrap_or(0),
        payload.is_active.unwrap_or(true),
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("A category with that slug or name already exists.")
        } else {
            tracing::error!(error = %err, "failed to insert category");
            AppError::Internal
        }
    })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.category_created",
        "category",
        Some(&row.id.to_string()),
        json!({ "slug": row.slug }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit category creation");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit create_category tx");
        AppError::Internal
    })?;

    Ok(CategoryResponse {
        category: map_category(row),
    })
}

pub async fn update_category(
    state: &AppState,
    actor_id: Uuid,
    category_id: Uuid,
    payload: UpdateCategoryPayload,
    meta: RequestMeta,
) -> Result<CategoryResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin update_category tx");
        AppError::Internal
    })?;

    let Some(existing) = repo::find_category_by_id(&mut *tx, category_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to find category");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Category not found."));
    };

    let slug = payload
        .slug
        .map_or(existing.slug, |s| s.trim().to_ascii_lowercase());
    let name = payload.name.map_or(existing.name, |s| s.trim().to_owned());
    let description = payload
        .description
        .map_or(existing.description, |s| s.trim().to_owned());
    let sort_order = payload.sort_order.unwrap_or(existing.sort_order);
    let is_active = payload.is_active.unwrap_or(existing.is_active);

    let mut fields = ErrorFields::new();
    if !is_valid_slug(&slug, 80) {
        push_err(
            &mut fields,
            "slug",
            "must be lowercase alphanumeric words separated by single hyphens",
        );
    }
    if name.is_empty() || name.chars().count() > 100 {
        push_err(&mut fields, "name", "must be between 1 and 100 characters");
    }
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let Some(updated) = repo::update_category(
        &mut tx,
        category_id,
        &slug,
        &name,
        &description,
        sort_order,
        is_active,
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("A category with that slug or name already exists.")
        } else {
            tracing::error!(error = %err, "failed to update category");
            AppError::Internal
        }
    })?
    else {
        return Err(AppError::not_found("Category not found."));
    };

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.category_updated",
        "category",
        Some(&updated.id.to_string()),
        json!({ "slug": updated.slug, "is_active": updated.is_active }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit category update");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit update_category tx");
        AppError::Internal
    })?;

    Ok(CategoryResponse {
        category: map_category(updated),
    })
}

pub async fn list_public_products(
    state: &AppState,
    query: PublicProductsListQuery,
) -> Result<PublicProductsListResponse, AppError> {
    let limit = query.limit.unwrap_or(DEFAULT_PUBLIC_LIMIT);
    if !(1..=MAX_PUBLIC_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_PUBLIC_LIMIT}."
        )));
    }

    let sort = query.sort.unwrap_or_default();
    let parsed_cursor = query
        .cursor
        .as_deref()
        .map(|c| decode_public_cursor(c, sort))
        .transpose()?;

    let category_slug = query
        .category
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let color_lower = query
        .color
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let search_lower = query
        .q
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    if let Some(ref s) = search_lower
        && s.chars().count() > 100
    {
        return Err(AppError::bad_request(
            "Search query must be at most 100 characters.",
        ));
    }

    let mut rows = repo::list_public_products_cursor(
        &state.db,
        sort.as_tag(),
        parsed_cursor.as_ref().and_then(|c| c.featured),
        parsed_cursor.as_ref().and_then(|c| c.published_at),
        parsed_cursor.as_ref().and_then(|c| c.min_price_paise),
        parsed_cursor.as_ref().map(|c| c.id),
        limit + 1,
        category_slug.as_deref(),
        color_lower.as_deref(),
        query.size.map(SizeCodeDto::as_db_str),
        query.featured,
        search_lower.as_deref(),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to list public products");
        AppError::Internal
    })?;

    let limit_usize = usize::try_from(limit).unwrap_or(12);
    let has_more = rows.len() > limit_usize;
    if has_more {
        rows.truncate(limit_usize);
    }

    let next_cursor = if has_more {
        rows.last().map(|last| {
            encode_public_cursor(&PublicCursor {
                sort,
                featured: Some(last.is_featured),
                published_at: Some(last.published_at),
                min_price_paise: Some(last.min_price_paise),
                id: last.id,
            })
        })
    } else {
        None
    };

    let product_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut variants_by_product = repo::fetch_variants_for_products(&state.db, &product_ids, true)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load variants for product list");
            AppError::Internal
        })?;
    let ready_media_rows = media_repo::list_ready_media_for_products(&state.db, &product_ids)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load primary images for product list");
            AppError::Internal
        })?;
    let mut primary_media_map: BTreeMap<Uuid, PublicMediaDto> = BTreeMap::new();
    for mr in ready_media_rows {
        let prod_id = mr.product_id;
        if primary_media_map.contains_key(&prod_id) {
            continue;
        }
        if let Some(dto) = media_service::map_ready_row_to_public(mr) {
            primary_media_map.insert(prod_id, dto);
        }
    }

    let all_variant_ids: Vec<Uuid> = variants_by_product
        .values()
        .flatten()
        .map(|v| v.id)
        .collect();
    let prev_since = OffsetDateTime::now_utc() - TimeDuration::days(30);
    let prev_30d_map = repo::fetch_prev_30d_lowest_prices(&state.db, &all_variant_ids, prev_since)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load 30-day price history");
            AppError::Internal
        })?;

    let mut summaries = Vec::with_capacity(rows.len());
    for row in rows {
        let variants = variants_by_product.remove(&row.id).unwrap_or_default();
        let colors = build_color_swatches(&variants);
        let mut size_set = BTreeSet::new();
        let mut in_stock = false;

        for v in &variants {
            if (v.stock_qty - v.reserved_qty) > 0 {
                in_stock = true;
                if let Some(sz) = SizeCodeDto::from_db_str(&v.size_code) {
                    size_set.insert(sz);
                }
            }
        }

        let cheapest = variants
            .iter()
            .min_by_key(|v| (v.price_paise, v.sort_order));
        let (mrp_paise, compare_at_price_paise) = if let Some(v) = cheapest {
            (
                v.mrp_paise,
                compute_compare_at_price(v.price_paise, prev_30d_map.get(&v.id).copied()),
            )
        } else {
            (row.min_price_paise, None)
        };

        summaries.push(PublicProductSummaryDto {
            id: row.id,
            slug: row.slug,
            title: row.title,
            subtitle: row.subtitle,
            category_slug: row.category_slug,
            category_name: row.category_name,
            fabric: row.fabric,
            allow_custom_size: row.allow_custom_size,
            is_featured: row.is_featured,
            min_price_paise: row.min_price_paise,
            mrp_paise,
            compare_at_price_paise,
            colors,
            available_sizes: size_set.into_iter().collect(),
            in_stock,
            primary_image: primary_media_map.remove(&row.id),
            published_at: row.published_at,
        });
    }

    Ok(PublicProductsListResponse {
        products: summaries,
        next_cursor,
    })
}

pub async fn get_public_product_by_slug(
    state: &AppState,
    raw_slug: &str,
) -> Result<PublicProductLookupResponse, AppError> {
    let slug = raw_slug.trim().to_ascii_lowercase();
    if !is_valid_slug(&slug, 140) {
        return Err(AppError::not_found("Product not found."));
    }

    if let Some(row) = repo::find_published_product_by_slug(&state.db, &slug)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load product by slug");
            AppError::Internal
        })?
    {
        let Some(cat_row) = repo::find_category_by_id(&state.db, row.category_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to load product category");
                AppError::Internal
            })?
        else {
            return Err(AppError::Internal);
        };

        let variant_rows = repo::list_variants_for_product(&state.db, row.id, true)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to load product variants");
                AppError::Internal
            })?;
        let variant_ids: Vec<Uuid> = variant_rows.iter().map(|v| v.id).collect();
        let prev_since = OffsetDateTime::now_utc() - TimeDuration::days(30);
        let prev_30d_map = repo::fetch_prev_30d_lowest_prices(&state.db, &variant_ids, prev_since)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to load variant 30-day prices");
                AppError::Internal
            })?;

        let colors = build_color_swatches(&variant_rows);
        let mut variants = Vec::with_capacity(variant_rows.len());
        for vr in variant_rows {
            variants.push(map_public_variant(vr, &prev_30d_map)?);
        }

        let media_rows = media_repo::list_ready_media_for_products(&state.db, &[row.id])
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to load public product media");
                AppError::Internal
            })?;
        let media = media_rows
            .into_iter()
            .filter_map(media_service::map_ready_row_to_public)
            .collect();

        let published_at = row.published_at.ok_or(AppError::Internal)?;
        return Ok(PublicProductLookupResponse {
            product: Some(PublicProductDetailDto {
                id: row.id,
                slug: row.slug,
                title: row.title,
                subtitle: row.subtitle,
                description: row.description,
                category: map_category(cat_row),
                fabric: row.fabric,
                embroidery: row.embroidery,
                allow_custom_size: row.allow_custom_size,
                is_featured: row.is_featured,
                generic_name: row.generic_name,
                net_quantity: row.net_quantity,
                material: row.material,
                care_instructions: row.care_instructions,
                country_of_origin: row.country_of_origin,
                manufacturer_details: row.manufacturer_details,
                consumer_care_contact: row.consumer_care_contact,
                manufacture_month_year: row.manufacture_month_year,
                hsn_code: row.hsn_code,
                colors,
                variants,
                media,
                published_at,
            }),
            redirect_to_slug: None,
        });
    }

    if let Some(target_slug) = repo::find_redirect_slug(&state.db, &slug)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lookup slug redirect");
            AppError::Internal
        })?
    {
        return Ok(PublicProductLookupResponse {
            product: None,
            redirect_to_slug: Some(target_slug),
        });
    }

    Err(AppError::not_found("Product not found."))
}

pub async fn list_admin_products(
    state: &AppState,
    query: AdminProductsListQuery,
) -> Result<AdminProductsListResponse, AppError> {
    let limit = query.limit.unwrap_or(DEFAULT_ADMIN_LIMIT);
    if !(1..=MAX_ADMIN_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_ADMIN_LIMIT}."
        )));
    }
    let cursor = query.cursor.as_deref().map(decode_cursor).transpose()?;
    let search_lower = query
        .q
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut rows = repo::list_admin_products_cursor(
        &state.db,
        cursor.map(|(ts, _)| ts),
        cursor.map(|(_, id)| id),
        limit + 1,
        query.status.map(ProductStatusDto::as_db_str),
        query.category_id,
        search_lower.as_deref(),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to list admin products");
        AppError::Internal
    })?;

    let limit_usize = usize::try_from(limit).unwrap_or(20);
    let has_more = rows.len() > limit_usize;
    if has_more {
        rows.truncate(limit_usize);
    }

    let next_cursor = if has_more {
        rows.last()
            .map(|last| encode_cursor(last.created_at, last.id))
    } else {
        None
    };

    let product_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let media_counts: BTreeMap<Uuid, i64> =
        media_repo::list_ready_media_counts_for_products(&state.db, &product_ids)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to load media counts for admin list");
                AppError::Internal
            })?
            .into_iter()
            .collect();

    let mut products = Vec::with_capacity(rows.len());
    for row in rows {
        let status = ProductStatusDto::from_db_str(&row.status).ok_or(AppError::Internal)?;
        let compliance = evaluate_product_compliance(ProductComplianceInput {
            generic_name: &row.generic_name,
            net_quantity: row.net_quantity,
            material: &row.material,
            care_instructions: &row.care_instructions,
            country_of_origin: &row.country_of_origin,
            manufacturer_details: &row.manufacturer_details,
            consumer_care_contact: &row.consumer_care_contact,
            manufacture_month_year: &row.manufacture_month_year,
            active_variant_count: row.active_variant_count,
        });
        products.push(AdminProductSummaryDto {
            id: row.id,
            slug: row.slug,
            title: row.title,
            category_id: row.category_id,
            category_name: row.category_name,
            status,
            is_featured: row.is_featured,
            allow_custom_size: row.allow_custom_size,
            active_variant_count: row.active_variant_count,
            ready_media_count: media_counts.get(&row.id).copied().unwrap_or(0),
            min_price_paise: row.min_price_paise,
            compliance,
            published_at: row.published_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        });
    }

    Ok(AdminProductsListResponse {
        products,
        next_cursor,
    })
}

async fn load_admin_product_detail(
    state: &AppState,
    product_id: Uuid,
) -> Result<AdminProductDetailResponse, AppError> {
    let Some(row) = repo::find_product_by_id(&state.db, product_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load product detail");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Product not found."));
    };

    let Some(cat) = repo::find_category_by_id(&state.db, row.category_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load category");
            AppError::Internal
        })?
    else {
        return Err(AppError::Internal);
    };

    let variant_rows = repo::list_variants_for_product(&state.db, row.id, false)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list admin variants");
            AppError::Internal
        })?;
    let active_variant_count = variant_rows.iter().filter(|v| v.is_active).count() as i64;
    let variant_ids: Vec<Uuid> = variant_rows.iter().map(|v| v.id).collect();
    let prev_since = OffsetDateTime::now_utc() - TimeDuration::days(30);
    let prev_30d_map = repo::fetch_prev_30d_lowest_prices(&state.db, &variant_ids, prev_since)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load variant 30-day prices");
            AppError::Internal
        })?;

    let mut variants = Vec::with_capacity(variant_rows.len());
    for vr in variant_rows {
        variants.push(map_admin_variant(vr, &prev_30d_map)?);
    }

    let media = media_service::list_admin_product_media(state, row.id).await?;

    let status = ProductStatusDto::from_db_str(&row.status).ok_or(AppError::Internal)?;
    let compliance = evaluate_product_compliance(ProductComplianceInput {
        generic_name: &row.generic_name,
        net_quantity: row.net_quantity,
        material: &row.material,
        care_instructions: &row.care_instructions,
        country_of_origin: &row.country_of_origin,
        manufacturer_details: &row.manufacturer_details,
        consumer_care_contact: &row.consumer_care_contact,
        manufacture_month_year: &row.manufacture_month_year,
        active_variant_count,
    });

    Ok(AdminProductDetailResponse {
        product: AdminProductDetailDto {
            id: row.id,
            slug: row.slug,
            title: row.title,
            subtitle: row.subtitle,
            description: row.description,
            category: map_category(cat),
            fabric: row.fabric,
            embroidery: row.embroidery,
            allow_custom_size: row.allow_custom_size,
            is_featured: row.is_featured,
            status,
            generic_name: row.generic_name,
            net_quantity: row.net_quantity,
            material: row.material,
            care_instructions: row.care_instructions,
            country_of_origin: row.country_of_origin,
            manufacturer_details: row.manufacturer_details,
            consumer_care_contact: row.consumer_care_contact,
            manufacture_month_year: row.manufacture_month_year,
            hsn_code: row.hsn_code,
            compliance,
            variants,
            media,
            published_at: row.published_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        },
    })
}

pub async fn get_admin_product(
    state: &AppState,
    product_id: Uuid,
) -> Result<AdminProductDetailResponse, AppError> {
    load_admin_product_detail(state, product_id).await
}

fn validate_product_fields(
    slug: &str,
    title: &str,
    net_quantity: i16,
    hsn_code: &str,
) -> Result<(), AppError> {
    let mut fields = ErrorFields::new();
    if !is_valid_slug(slug, 140) {
        push_err(
            &mut fields,
            "slug",
            "must be lowercase alphanumeric words separated by single hyphens (max 140 chars)",
        );
    }
    if title.is_empty() || title.chars().count() > 180 {
        push_err(&mut fields, "title", "must be between 1 and 180 characters");
    }
    if !(1..=20).contains(&net_quantity) {
        push_err(&mut fields, "net_quantity", "must be between 1 and 20");
    }
    if !hsn_code.is_empty()
        && (!(4..=8).contains(&hsn_code.len()) || !hsn_code.bytes().all(|b| b.is_ascii_digit()))
    {
        push_err(&mut fields, "hsn_code", "must be 4 to 8 numeric digits");
    }
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }
    Ok(())
}

pub async fn create_product(
    state: &AppState,
    actor_id: Uuid,
    payload: CreateProductPayload,
    meta: RequestMeta,
) -> Result<AdminProductDetailResponse, AppError> {
    let slug = payload.slug.trim().to_ascii_lowercase();
    let title = payload.title.trim().to_owned();
    let net_quantity = payload.net_quantity.unwrap_or(1);
    let hsn_code = payload.hsn_code.unwrap_or_default().trim().to_owned();
    validate_product_fields(&slug, &title, net_quantity, &hsn_code)?;

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin create_product tx");
        AppError::Internal
    })?;

    if repo::find_category_by_id(&mut *tx, payload.category_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to check category in create_product");
            AppError::Internal
        })?
        .is_none()
    {
        return Err(AppError::bad_request("Category does not exist."));
    }

    let row = repo::insert_product(
        &mut tx,
        payload.category_id,
        &slug,
        &title,
        payload.subtitle.unwrap_or_default().trim(),
        payload.description.unwrap_or_default().trim(),
        payload.fabric.unwrap_or_default().trim(),
        payload.embroidery.unwrap_or_default().trim(),
        payload.allow_custom_size.unwrap_or(false),
        payload.is_featured.unwrap_or(false),
        payload.generic_name.unwrap_or_default().trim(),
        net_quantity,
        payload.material.unwrap_or_default().trim(),
        payload.care_instructions.unwrap_or_default().trim(),
        payload
            .country_of_origin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("India"),
        payload.manufacturer_details.unwrap_or_default().trim(),
        payload.consumer_care_contact.unwrap_or_default().trim(),
        payload.manufacture_month_year.unwrap_or_default().trim(),
        &hsn_code,
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("A product with that slug already exists.")
        } else {
            tracing::error!(error = %err, "failed to insert product");
            AppError::Internal
        }
    })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.product_created",
        "product",
        Some(&row.id.to_string()),
        json!({ "slug": row.slug }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit product creation");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit create_product tx");
        AppError::Internal
    })?;

    load_admin_product_detail(state, row.id).await
}

pub async fn update_product(
    state: &AppState,
    actor_id: Uuid,
    product_id: Uuid,
    payload: UpdateProductPayload,
    meta: RequestMeta,
) -> Result<AdminProductDetailResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin update_product tx");
        AppError::Internal
    })?;

    let Some(existing) = repo::lock_product_by_id(&mut tx, product_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock product");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Product not found."));
    };

    let category_id = payload.category_id.unwrap_or(existing.category_id);
    if category_id != existing.category_id
        && repo::find_category_by_id(&mut *tx, category_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to validate new category_id");
                AppError::Internal
            })?
            .is_none()
    {
        return Err(AppError::bad_request("Category does not exist."));
    }

    let slug = payload
        .slug
        .map_or_else(|| existing.slug.clone(), |s| s.trim().to_ascii_lowercase());
    let title = payload
        .title
        .map_or(existing.title, |s| s.trim().to_owned());
    let subtitle = payload
        .subtitle
        .map_or(existing.subtitle, |s| s.trim().to_owned());
    let description = payload
        .description
        .map_or(existing.description, |s| s.trim().to_owned());
    let fabric = payload
        .fabric
        .map_or(existing.fabric, |s| s.trim().to_owned());
    let embroidery = payload
        .embroidery
        .map_or(existing.embroidery, |s| s.trim().to_owned());
    let allow_custom_size = payload
        .allow_custom_size
        .unwrap_or(existing.allow_custom_size);
    let is_featured = payload.is_featured.unwrap_or(existing.is_featured);
    let generic_name = payload
        .generic_name
        .map_or(existing.generic_name, |s| s.trim().to_owned());
    let net_quantity = payload.net_quantity.unwrap_or(existing.net_quantity);
    let material = payload
        .material
        .map_or(existing.material, |s| s.trim().to_owned());
    let care_instructions = payload
        .care_instructions
        .map_or(existing.care_instructions, |s| s.trim().to_owned());
    let country_of_origin = payload
        .country_of_origin
        .map_or(existing.country_of_origin, |s| s.trim().to_owned());
    let manufacturer_details = payload
        .manufacturer_details
        .map_or(existing.manufacturer_details, |s| s.trim().to_owned());
    let consumer_care_contact = payload
        .consumer_care_contact
        .map_or(existing.consumer_care_contact, |s| s.trim().to_owned());
    let manufacture_month_year = payload
        .manufacture_month_year
        .map_or(existing.manufacture_month_year, |s| s.trim().to_owned());
    let hsn_code = payload
        .hsn_code
        .map_or(existing.hsn_code, |s| s.trim().to_owned());

    validate_product_fields(&slug, &title, net_quantity, &hsn_code)?;

    let existing_status =
        ProductStatusDto::from_db_str(&existing.status).ok_or(AppError::Internal)?;
    let next_status = payload.status.unwrap_or(existing_status);
    let active_variant_count = repo::count_active_variants_for_product(&mut tx, product_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to count active variants");
            AppError::Internal
        })?;

    if next_status == ProductStatusDto::Published {
        let compliance = evaluate_product_compliance(ProductComplianceInput {
            generic_name: &generic_name,
            net_quantity,
            material: &material,
            care_instructions: &care_instructions,
            country_of_origin: &country_of_origin,
            manufacturer_details: &manufacturer_details,
            consumer_care_contact: &consumer_care_contact,
            manufacture_month_year: &manufacture_month_year,
            active_variant_count,
        });
        if !compliance.publishable {
            let mut fields = ErrorFields::new();
            for field in &compliance.missing_fields {
                push_err(
                    &mut fields,
                    field,
                    "required before publishing this product",
                );
            }
            return Err(AppError::validation(
                "Missing mandatory disclosures or active variant required to publish.",
                fields,
            ));
        }
    }

    let next_published_at = match next_status {
        ProductStatusDto::Published => Some(
            existing
                .published_at
                .unwrap_or_else(OffsetDateTime::now_utc),
        ),
        ProductStatusDto::Draft | ProductStatusDto::Archived => existing.published_at,
    };

    if slug != existing.slug && existing.published_at.is_some() {
        repo::record_slug_redirect(&mut tx, &existing.slug, &slug, product_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to record product slug redirect");
                AppError::Internal
            })?;
    }

    let updated = repo::update_product(
        &mut tx,
        product_id,
        category_id,
        &slug,
        &title,
        &subtitle,
        &description,
        &fabric,
        &embroidery,
        allow_custom_size,
        is_featured,
        next_status.as_db_str(),
        &generic_name,
        net_quantity,
        &material,
        &care_instructions,
        &country_of_origin,
        &manufacturer_details,
        &consumer_care_contact,
        &manufacture_month_year,
        &hsn_code,
        next_published_at,
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("A product with that slug already exists.")
        } else {
            tracing::error!(error = %err, "failed to update product");
            AppError::Internal
        }
    })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.product_updated",
        "product",
        Some(&updated.id.to_string()),
        json!({
            "slug": updated.slug,
            "status": updated.status,
        }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit product update");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit update_product tx");
        AppError::Internal
    })?;

    load_admin_product_detail(state, product_id).await
}

#[allow(clippy::too_many_arguments)]
fn validate_variant_fields(
    sku: &str,
    color_name: &str,
    color_hex: &str,
    price_paise: i64,
    mrp_paise: i64,
    stock_qty: i32,
    reserved_qty: i32,
    weight_grams: i32,
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
) -> Result<(), AppError> {
    let mut fields = ErrorFields::new();
    if sku.is_empty() || sku.chars().count() > 64 {
        push_err(&mut fields, "sku", "must be between 1 and 64 characters");
    }
    if color_name.is_empty() || color_name.chars().count() > 60 {
        push_err(
            &mut fields,
            "color_name",
            "must be between 1 and 60 characters",
        );
    }
    if !is_valid_hex_color(color_hex) {
        push_err(&mut fields, "color_hex", "must be a #RRGGBB hex color");
    }
    if price_paise <= 0 {
        push_err(&mut fields, "price_paise", "must be greater than 0");
    } else if is_ambiguous_garment_price_paise(price_paise) {
        push_err(
            &mut fields,
            "price_paise",
            "tax-inclusive prices from Rs 2,625.01 to Rs 2,950.00 (262501-295000 paise) are temporarily rejected pending CA GST clarification",
        );
    }
    if mrp_paise < price_paise {
        push_err(
            &mut fields,
            "mrp_paise",
            "must be greater than or equal to price_paise",
        );
    }
    if stock_qty < 0 {
        push_err(&mut fields, "stock_qty", "must not be negative");
    }
    if stock_qty < reserved_qty {
        push_err(
            &mut fields,
            "stock_qty",
            "must be at least current reserved_qty",
        );
    }
    if !(1..=50_000).contains(&weight_grams) {
        push_err(&mut fields, "weight_grams", "must be between 1 and 50000 g");
    }
    for (name, val) in [
        ("length_cm", length_cm),
        ("width_cm", width_cm),
        ("height_cm", height_cm),
    ] {
        if val.is_some_and(|v| v <= 0) {
            push_err(&mut fields, name, "must be positive when provided");
        }
    }
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }
    Ok(())
}

pub async fn create_variant(
    state: &AppState,
    actor_id: Uuid,
    product_id: Uuid,
    payload: CreateVariantPayload,
    meta: RequestMeta,
) -> Result<AdminVariantResponse, AppError> {
    let sku = payload.sku.trim().to_owned();
    let color_name = payload.color_name.trim().to_owned();
    let color_hex = payload.color_hex.trim().to_ascii_uppercase();
    let weight_grams = payload.weight_grams.unwrap_or(500);
    let is_active = payload.is_active.unwrap_or(true);
    let sort_order = payload.sort_order.unwrap_or(0);

    validate_variant_fields(
        &sku,
        &color_name,
        &color_hex,
        payload.price_paise,
        payload.mrp_paise,
        payload.stock_qty,
        0,
        weight_grams,
        payload.length_cm,
        payload.width_cm,
        payload.height_cm,
    )?;

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin create_variant tx");
        AppError::Internal
    })?;

    if repo::lock_product_by_id(&mut tx, product_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock product in create_variant");
            AppError::Internal
        })?
        .is_none()
    {
        return Err(AppError::not_found("Product not found."));
    }

    let variant = repo::insert_variant(
        &mut tx,
        product_id,
        &sku,
        &color_name,
        &color_hex,
        payload.size_code.as_db_str(),
        payload.price_paise,
        payload.mrp_paise,
        payload.stock_qty,
        weight_grams,
        payload.length_cm,
        payload.width_cm,
        payload.height_cm,
        is_active,
        sort_order,
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("SKU or (color, size) variant already exists.")
        } else {
            tracing::error!(error = %err, "failed to insert variant");
            AppError::Internal
        }
    })?;

    repo::insert_price_history(&mut tx, variant.id, variant.price_paise, Some(actor_id))
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to record initial variant price history");
            AppError::Internal
        })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.variant_created",
        "variant",
        Some(&variant.id.to_string()),
        json!({ "product_id": product_id, "sku": variant.sku, "price_paise": variant.price_paise }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit variant creation");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit create_variant tx");
        AppError::Internal
    })?;

    let history = repo::list_price_history(&state.db, variant.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to fetch variant price history");
            AppError::Internal
        })?;
    let empty_prev = BTreeMap::new();
    Ok(AdminVariantResponse {
        variant: map_admin_variant(variant, &empty_prev)?,
        price_history: history
            .into_iter()
            .map(|h| PriceHistoryPointDto {
                id: h.id,
                price_paise: h.price_paise,
                recorded_by: h.recorded_by,
                recorded_at: h.recorded_at,
            })
            .collect(),
    })
}

pub async fn update_variant(
    state: &AppState,
    actor_id: Uuid,
    variant_id: Uuid,
    payload: UpdateVariantPayload,
    meta: RequestMeta,
) -> Result<AdminVariantResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin update_variant tx");
        AppError::Internal
    })?;

    let Some(existing) = repo::lock_variant_by_id(&mut tx, variant_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock variant");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Variant not found."));
    };

    let sku = payload.sku.map_or(existing.sku, |s| s.trim().to_owned());
    let color_name = payload
        .color_name
        .map_or(existing.color_name, |s| s.trim().to_owned());
    let color_hex = payload
        .color_hex
        .map_or(existing.color_hex, |s| s.trim().to_ascii_uppercase());
    let existing_size = SizeCodeDto::from_db_str(&existing.size_code).ok_or(AppError::Internal)?;
    let size_code = payload.size_code.unwrap_or(existing_size);
    let price_paise = payload.price_paise.unwrap_or(existing.price_paise);
    let mrp_paise = payload.mrp_paise.unwrap_or(existing.mrp_paise);
    let stock_qty = payload.stock_qty.unwrap_or(existing.stock_qty);
    let weight_grams = payload.weight_grams.unwrap_or(existing.weight_grams);
    let length_cm = payload.length_cm.or(existing.length_cm);
    let width_cm = payload.width_cm.or(existing.width_cm);
    let height_cm = payload.height_cm.or(existing.height_cm);
    let is_active = payload.is_active.unwrap_or(existing.is_active);
    let sort_order = payload.sort_order.unwrap_or(existing.sort_order);

    validate_variant_fields(
        &sku,
        &color_name,
        &color_hex,
        price_paise,
        mrp_paise,
        stock_qty,
        existing.reserved_qty,
        weight_grams,
        length_cm,
        width_cm,
        height_cm,
    )?;

    let updated = repo::update_variant(
        &mut tx,
        variant_id,
        &sku,
        &color_name,
        &color_hex,
        size_code.as_db_str(),
        price_paise,
        mrp_paise,
        stock_qty,
        weight_grams,
        length_cm,
        width_cm,
        height_cm,
        is_active,
        sort_order,
    )
    .await
    .map_err(|err| {
        if is_unique_violation(&err) {
            AppError::conflict("SKU or (color, size) variant already exists.")
        } else {
            tracing::error!(error = %err, "failed to update variant");
            AppError::Internal
        }
    })?;

    if updated.price_paise != existing.price_paise {
        repo::insert_price_history(&mut tx, updated.id, updated.price_paise, Some(actor_id))
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to record updated variant price history");
                AppError::Internal
            })?;
    }

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(ipnet::IpNet::from),
        meta.request_id.as_deref(),
        "catalog.variant_updated",
        "variant",
        Some(&updated.id.to_string()),
        json!({
            "sku": updated.sku,
            "price_paise": updated.price_paise,
            "stock_qty": updated.stock_qty,
            "is_active": updated.is_active,
        }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to audit variant update");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit update_variant tx");
        AppError::Internal
    })?;

    let history = repo::list_price_history(&state.db, updated.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list price history");
            AppError::Internal
        })?;
    let prev_since = OffsetDateTime::now_utc() - TimeDuration::days(30);
    let prev_map = repo::fetch_prev_30d_lowest_prices(&state.db, &[updated.id], prev_since)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to compute compare_at price");
            AppError::Internal
        })?;

    Ok(AdminVariantResponse {
        variant: map_admin_variant(updated, &prev_map)?,
        price_history: history
            .into_iter()
            .map(|h| PriceHistoryPointDto {
                id: h.id,
                price_paise: h.price_paise,
                recorded_by: h.recorded_by,
                recorded_at: h.recorded_at,
            })
            .collect(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn validates_slugs_hex_and_ambiguous_gst_band() {
        assert!(is_valid_slug("ivory-linen-coord-set", 140));
        assert!(!is_valid_slug("Ivory-Set", 140));
        assert!(!is_valid_slug("-ivory", 140));
        assert!(!is_valid_slug("ivory--set", 140));

        assert!(is_valid_hex_color("#FAF8F5"));
        assert!(!is_valid_hex_color("FAF8F5"));
        assert!(!is_valid_hex_color("#GGG000"));

        assert!(!is_ambiguous_garment_price_paise(262_500));
        assert!(is_ambiguous_garment_price_paise(262_501));
        assert!(is_ambiguous_garment_price_paise(280_000));
        assert!(is_ambiguous_garment_price_paise(295_000));
        assert!(!is_ambiguous_garment_price_paise(295_001));
    }

    #[test]
    fn round_trips_public_cursors_and_rejects_sort_mismatch() {
        let cur = PublicCursor {
            sort: ProductSortDto::Featured,
            featured: Some(true),
            published_at: Some(OffsetDateTime::now_utc()),
            min_price_paise: None,
            id: Uuid::new_v4(),
        };
        let encoded = encode_public_cursor(&cur);
        let decoded = decode_public_cursor(&encoded, ProductSortDto::Featured).unwrap();
        assert_eq!(decoded.id, cur.id);
        assert_eq!(decoded.featured, Some(true));
        assert!(decode_public_cursor(&encoded, ProductSortDto::Newest).is_err());
    }

    #[test]
    fn evaluates_mandatory_compliance_fields() {
        let bad = evaluate_product_compliance(ProductComplianceInput {
            generic_name: "Women Co-ord Set",
            net_quantity: 2,
            material: "100% Linen",
            care_instructions: "",
            country_of_origin: "India",
            manufacturer_details: "Rabistha Atelier",
            consumer_care_contact: "care@rabistha.in",
            manufacture_month_year: "Jan 2027",
            active_variant_count: 0,
        });
        assert!(!bad.publishable);
        assert_eq!(bad.missing_fields, vec!["care_instructions", "variants"]);
    }
}
