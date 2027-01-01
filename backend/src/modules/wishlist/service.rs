use std::collections::BTreeMap;

use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    error::AppError,
    modules::{
        catalog::{repo as catalog_repo, service::compute_compare_at_price},
        media::{dto::PublicMediaDto, repo as media_repo, service as media_service},
        wishlist::{
            dto::{WishlistItemDto, WishlistListResponse, WishlistMutationResponse},
            repo,
        },
    },
    state::AppState,
};

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "wishlist database operation failed");
    AppError::Internal
}

pub async fn list_wishlist(
    state: &AppState,
    user_id: Uuid,
) -> Result<WishlistListResponse, AppError> {
    let rows = repo::list_wishlist_items(&state.db, user_id)
        .await
        .map_err(db_err)?;
    if rows.is_empty() {
        return Ok(WishlistListResponse { items: Vec::new() });
    }

    let mut product_ids: Vec<Uuid> = rows.iter().map(|r| r.product_id).collect();
    product_ids.sort();
    product_ids.dedup();

    let mut variant_ids: Vec<Uuid> = rows.iter().filter_map(|r| r.min_variant_id).collect();
    variant_ids.sort();
    variant_ids.dedup();

    let since = OffsetDateTime::now_utc() - TimeDuration::days(30);
    let prev_30d = catalog_repo::fetch_prev_30d_lowest_prices(&state.db, &variant_ids, since)
        .await
        .map_err(db_err)?;

    let ready_media = media_repo::list_ready_media_for_products(&state.db, &product_ids)
        .await
        .map_err(db_err)?;
    let mut media_by_product: BTreeMap<Uuid, Vec<PublicMediaDto>> = BTreeMap::new();
    for m in ready_media {
        let product_id = m.product_id;
        if let Some(dto) = media_service::map_ready_row_to_public(m) {
            media_by_product.entry(product_id).or_default().push(dto);
        }
    }

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let compare_at_price_paise = row.min_variant_id.and_then(|vid| {
            compute_compare_at_price(row.min_price_paise, prev_30d.get(&vid).copied())
        });
        let media_list = media_by_product
            .get(&row.product_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let primary_image = media_service::pick_preferred_product_media(
            media_list,
            row.preferred_color_name.as_deref(),
        );

        items.push(WishlistItemDto {
            product_id: row.product_id,
            slug: row.slug,
            title: row.title,
            subtitle: row.subtitle,
            category_name: row.category_name,
            fabric: row.fabric,
            allow_custom_size: row.allow_custom_size,
            preferred_variant_id: row.preferred_variant_id,
            preferred_color_name: row.preferred_color_name,
            preferred_color_hex: row.preferred_color_hex,
            min_price_paise: row.min_price_paise,
            mrp_paise: row.mrp_paise,
            compare_at_price_paise,
            in_stock: row.in_stock,
            primary_image,
            added_at: row.added_at,
        });
    }

    Ok(WishlistListResponse { items })
}

pub async fn save_wishlist_item(
    state: &AppState,
    user_id: Uuid,
    product_id: Uuid,
    preferred_variant_id: Option<Uuid>,
) -> Result<WishlistMutationResponse, AppError> {
    let exists = repo::published_product_exists(&state.db, product_id)
        .await
        .map_err(db_err)?;
    if !exists {
        return Err(AppError::not_found("Product not found."));
    }

    if let Some(vid) = preferred_variant_id {
        let valid_variant = repo::active_variant_belongs_to_product(&state.db, vid, product_id)
            .await
            .map_err(db_err)?;
        if !valid_variant {
            return Err(AppError::bad_request(
                "Selected colourway variant does not belong to this product.",
            ));
        }
    }

    repo::upsert_wishlist_item(&state.db, user_id, product_id, preferred_variant_id)
        .await
        .map_err(db_err)?;

    Ok(WishlistMutationResponse {
        saved: true,
        product_id,
        preferred_variant_id,
    })
}

pub async fn remove_wishlist_item(
    state: &AppState,
    user_id: Uuid,
    product_id: Uuid,
) -> Result<WishlistMutationResponse, AppError> {
    repo::delete_wishlist_item(&state.db, user_id, product_id)
        .await
        .map_err(db_err)?;

    Ok(WishlistMutationResponse {
        saved: false,
        product_id,
        preferred_variant_id: None,
    })
}
