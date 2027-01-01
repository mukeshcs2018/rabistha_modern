use std::collections::BTreeMap;

use sqlx::{PgPool, Postgres, Transaction};
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    modules::{
        auth::service::{generate_session_token, hash_session_token},
        cart::{
            dto::{
                AddCartItemPayload, CUSTOM_LEAD_TIME_MAX_DAYS, CUSTOM_LEAD_TIME_MIN_DAYS,
                CUSTOM_SURCHARGE_PERCENT, CartDto, CartItemDto, CreateMeasurementProfilePayload,
                CustomMeasurementsDto, CustomerMeasurementProfileDto, MeasurementProfileResponse,
                MeasurementProfilesListResponse, UpdateCartItemPayload, XL_MAX_BUST_IN,
                XL_MAX_HIP_IN, XL_MAX_WAIST_IN,
            },
            repo,
        },
        catalog::{
            repo as catalog_repo,
            service::{compute_compare_at_price, is_ambiguous_garment_price_paise},
        },
        media::{dto::PublicMediaDto, repo as media_repo, service as media_service},
    },
    state::AppState,
};

pub const MAX_QTY_PER_ITEM: i32 = 10;
pub const MAX_CART_LINES: i64 = 25;
pub const MAX_MEASUREMENT_PROFILES: i64 = 10;
pub const GUEST_CART_TTL_DAYS: i64 = 14;

#[derive(Debug, Clone, Copy)]
pub enum CartOwner {
    User(Uuid),
    GuestHash([u8; 32]),
}

#[derive(Debug, Clone)]
pub struct AddCartItemResult {
    pub cart: CartDto,
    pub new_guest_token: Option<String>,
}

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "cart database operation failed");
    AppError::Internal
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    err.as_database_error().and_then(|e| e.code()).as_deref() == Some("23505")
}

fn push_err(fields: &mut ErrorFields, field: &str, msg: &str) {
    fields
        .entry(field.to_owned())
        .or_default()
        .push(msg.to_owned());
}

fn round_two_decimals(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn check_inch_field(
    fields: &mut ErrorFields,
    name: &str,
    raw: f64,
    min_in: f64,
    max_in: f64,
) -> f64 {
    if !raw.is_finite() || raw < min_in || raw > max_in {
        push_err(
            fields,
            name,
            &format!("must be between {min_in:.0} and {max_in:.0} inches"),
        );
        return raw;
    }
    round_two_decimals(raw)
}

pub fn validate_and_normalize_measurements(
    input: &CustomMeasurementsDto,
    field_prefix: &str,
) -> Result<CustomMeasurementsDto, AppError> {
    let mut fields = ErrorFields::new();
    let bust_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}bust_in"),
        input.bust_in,
        24.0,
        66.0,
    );
    let waist_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}waist_in"),
        input.waist_in,
        20.0,
        62.0,
    );
    let hip_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}hip_in"),
        input.hip_in,
        26.0,
        70.0,
    );
    let shoulder_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}shoulder_in"),
        input.shoulder_in,
        11.0,
        24.0,
    );
    let sleeve_length_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}sleeve_length_in"),
        input.sleeve_length_in,
        3.0,
        30.0,
    );
    let top_length_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}top_length_in"),
        input.top_length_in,
        12.0,
        65.0,
    );
    let bottom_length_in = check_inch_field(
        &mut fields,
        &format!("{field_prefix}bottom_length_in"),
        input.bottom_length_in,
        14.0,
        55.0,
    );

    if !fields.is_empty() {
        return Err(AppError::validation(
            "Please check the custom size measurements.",
            fields,
        ));
    }

    Ok(CustomMeasurementsDto {
        bust_in,
        waist_in,
        hip_in,
        shoulder_in,
        sleeve_length_in,
        top_length_in,
        bottom_length_in,
    })
}

#[must_use]
pub fn measurements_exceed_xl(m: &CustomMeasurementsDto) -> bool {
    m.bust_in > XL_MAX_BUST_IN || m.waist_in > XL_MAX_WAIST_IN || m.hip_in > XL_MAX_HIP_IN
}

#[must_use]
pub fn compute_custom_pricing(
    base_price_paise: i64,
    m: &CustomMeasurementsDto,
) -> (bool, i64, i64) {
    let is_above_xl = measurements_exceed_xl(m);
    let surcharge_paise = if is_above_xl {
        (base_price_paise * CUSTOM_SURCHARGE_PERCENT + 50) / 100
    } else {
        0
    };
    (
        is_above_xl,
        surcharge_paise,
        base_price_paise + surcharge_paise,
    )
}

fn normalize_custom_note(raw: Option<&str>) -> Result<String, AppError> {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.chars().count() > 300 {
        let mut fields = ErrorFields::new();
        push_err(&mut fields, "custom_note", "must be at most 300 characters");
        return Err(AppError::validation("Validation failed.", fields));
    }
    Ok(trimmed.to_owned())
}

fn validate_quantity(raw: i32) -> Result<i32, AppError> {
    if !(1..=MAX_QTY_PER_ITEM).contains(&raw) {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "quantity",
            &format!("must be between 1 and {MAX_QTY_PER_ITEM}"),
        );
        return Err(AppError::validation("Invalid item quantity.", fields));
    }
    Ok(raw)
}

#[must_use]
pub fn empty_cart_dto() -> CartDto {
    CartDto {
        id: None,
        items: Vec::new(),
        item_count: 0,
        subtotal_paise: 0,
        has_custom_items: false,
        has_unavailable_items: false,
        has_ambiguous_gst_items: false,
        custom_lead_time_days_min: CUSTOM_LEAD_TIME_MIN_DAYS,
        custom_lead_time_days_max: CUSTOM_LEAD_TIME_MAX_DAYS,
        warnings: Vec::new(),
    }
}

fn guest_expiry_at(now: OffsetDateTime) -> OffsetDateTime {
    now + TimeDuration::days(GUEST_CART_TTL_DAYS)
}

pub async fn get_cart(state: &AppState, owner: Option<CartOwner>) -> Result<CartDto, AppError> {
    let Some(owner) = owner else {
        return Ok(empty_cart_dto());
    };

    let now = OffsetDateTime::now_utc();
    let cart = match owner {
        CartOwner::User(user_id) => repo::find_active_cart_by_user(&state.db, user_id, now).await,
        CartOwner::GuestHash(hash) => {
            repo::find_active_cart_by_guest_hash(&state.db, &hash, now).await
        }
    }
    .map_err(db_err)?;

    let Some(cart_row) = cart else {
        return Ok(empty_cart_dto());
    };

    repo::touch_cart_expiry(&state.db, cart_row.id, guest_expiry_at(now))
        .await
        .map_err(db_err)?;

    hydrate_cart(&state.db, cart_row.id).await
}

pub async fn add_item(
    state: &AppState,
    owner: Option<CartOwner>,
    payload: AddCartItemPayload,
) -> Result<AddCartItemResult, AppError> {
    let quantity = validate_quantity(payload.quantity.unwrap_or(1))?;
    let is_custom = payload.is_custom_size.unwrap_or(false);

    let (measurements_json, custom_note) = if is_custom {
        let Some(raw_measurements) = payload.measurements.as_ref() else {
            let mut fields = ErrorFields::new();
            push_err(
                &mut fields,
                "measurements",
                "all 7 body measurements in inches are required for custom size",
            );
            return Err(AppError::validation(
                "Custom measurements required.",
                fields,
            ));
        };
        let normalized = validate_and_normalize_measurements(raw_measurements, "measurements.")?;
        let json_val = serde_json::to_value(&normalized).map_err(|_| AppError::Internal)?;
        let note = normalize_custom_note(payload.custom_note.as_deref())?;
        (Some(json_val), note)
    } else {
        if payload.measurements.is_some()
            || payload
                .custom_note
                .as_deref()
                .is_some_and(|n| !n.trim().is_empty())
        {
            return Err(AppError::bad_request(
                "Measurements and custom notes are only allowed when custom sizing is selected.",
            ));
        }
        (None, String::new())
    };

    let now = OffsetDateTime::now_utc();
    let expires_at = guest_expiry_at(now);

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let target = repo::load_variant_target_tx(&mut tx, payload.variant_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Selected garment variant was not found."))?;

    if !target.is_active || !target.category_is_active || target.product_status != "published" {
        return Err(AppError::bad_request(
            "This garment option is not currently available for purchase.",
        ));
    }

    let (target_variant_id, available_qty) = if is_custom {
        if !target.allow_custom_size {
            return Err(AppError::bad_request(
                "Custom sizing is not available for this garment.",
            ));
        }
        (target.canonical_variant_id, None)
    } else {
        let avail = (target.stock_qty - target.reserved_qty).max(0);
        if avail <= 0 {
            return Err(AppError::conflict(
                "Selected size is currently out of stock.",
            ));
        }
        (target.id, Some(avail))
    };

    let (cart_id, new_guest_token) = match owner {
        Some(CartOwner::User(user_id)) => {
            let id = repo::get_or_create_user_cart_tx(&mut tx, user_id, expires_at)
                .await
                .map_err(db_err)?;
            (id, None)
        }
        Some(CartOwner::GuestHash(hash)) => {
            let id = repo::get_or_create_guest_cart_tx(&mut tx, &hash, expires_at)
                .await
                .map_err(db_err)?;
            (id, None)
        }
        None => {
            let (raw_token, token_hash) = generate_session_token()?;
            let id = repo::get_or_create_guest_cart_tx(&mut tx, &token_hash, expires_at)
                .await
                .map_err(db_err)?;
            (id, Some(raw_token))
        }
    };

    if is_custom {
        let json_ref = measurements_json.as_ref().ok_or(AppError::Internal)?;
        if let Some((item_id, old_qty)) = repo::find_matching_custom_item_tx(
            &mut tx,
            cart_id,
            target_variant_id,
            json_ref,
            &custom_note,
        )
        .await
        .map_err(db_err)?
        {
            let new_qty = old_qty + quantity;
            if new_qty > MAX_QTY_PER_ITEM {
                return Err(AppError::bad_request(format!(
                    "You can add at most {MAX_QTY_PER_ITEM} pieces per custom configuration."
                )));
            }
            repo::update_cart_item_tx(&mut tx, item_id, new_qty, Some(json_ref), &custom_note)
                .await
                .map_err(db_err)?;
        } else {
            ensure_cart_line_capacity(&mut tx, cart_id).await?;
            repo::insert_cart_item_tx(
                &mut tx,
                cart_id,
                target_variant_id,
                quantity,
                true,
                Some(json_ref),
                &custom_note,
            )
            .await
            .map_err(db_err)?;
        }
    } else {
        let avail = available_qty.ok_or(AppError::Internal)?;
        if let Some((item_id, old_qty)) =
            repo::find_standard_item_tx(&mut tx, cart_id, target_variant_id)
                .await
                .map_err(db_err)?
        {
            let new_qty = old_qty + quantity;
            if new_qty > MAX_QTY_PER_ITEM {
                return Err(AppError::bad_request(format!(
                    "You can order at most {MAX_QTY_PER_ITEM} pieces of the same size."
                )));
            }
            if new_qty > avail {
                return Err(AppError::conflict(format!(
                    "Only {avail} piece(s) left in stock for this size."
                )));
            }
            repo::update_cart_item_tx(&mut tx, item_id, new_qty, None, "")
                .await
                .map_err(db_err)?;
        } else {
            ensure_cart_line_capacity(&mut tx, cart_id).await?;
            if quantity > avail {
                return Err(AppError::conflict(format!(
                    "Only {avail} piece(s) left in stock for this size."
                )));
            }
            repo::insert_cart_item_tx(
                &mut tx,
                cart_id,
                target_variant_id,
                quantity,
                false,
                None,
                "",
            )
            .await
            .map_err(db_err)?;
        }
    }

    repo::touch_cart_expiry(&mut *tx, cart_id, expires_at)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let cart = hydrate_cart(&state.db, cart_id).await?;
    Ok(AddCartItemResult {
        cart,
        new_guest_token,
    })
}

async fn ensure_cart_line_capacity(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
) -> Result<(), AppError> {
    let lines = repo::count_cart_lines_tx(tx, cart_id)
        .await
        .map_err(db_err)?;
    if lines >= MAX_CART_LINES {
        return Err(AppError::bad_request(format!(
            "Shopping bag can hold at most {MAX_CART_LINES} distinct line items."
        )));
    }
    Ok(())
}

async fn resolve_active_cart_id(
    pool: &PgPool,
    owner: Option<CartOwner>,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, AppError> {
    let Some(owner) = owner else {
        return Ok(None);
    };
    let found = match owner {
        CartOwner::User(user_id) => repo::find_active_cart_by_user(pool, user_id, now).await,
        CartOwner::GuestHash(hash) => repo::find_active_cart_by_guest_hash(pool, &hash, now).await,
    }
    .map_err(db_err)?;
    Ok(found.map(|c| c.id))
}

pub async fn update_item(
    state: &AppState,
    owner: Option<CartOwner>,
    item_id: Uuid,
    payload: UpdateCartItemPayload,
) -> Result<CartDto, AppError> {
    let now = OffsetDateTime::now_utc();
    let cart_id = resolve_active_cart_id(&state.db, owner, now)
        .await?
        .ok_or_else(|| AppError::not_found("Bag item not found."))?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let existing = repo::lock_cart_item_for_owner_tx(&mut tx, item_id, cart_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Bag item not found."))?;

    let next_qty = match payload.quantity {
        Some(qty) => validate_quantity(qty)?,
        None => existing.quantity,
    };

    if !existing.is_custom_size {
        if payload.measurements.is_some()
            || payload
                .custom_note
                .as_deref()
                .is_some_and(|n| !n.trim().is_empty())
        {
            return Err(AppError::bad_request(
                "Custom measurements cannot be attached to a standard-size item.",
            ));
        }

        if !existing.variant_is_active
            || !existing.category_is_active
            || existing.product_status != "published"
        {
            return Err(AppError::bad_request(
                "This item is no longer available; please remove it from your bag.",
            ));
        }

        let avail = (existing.stock_qty - existing.reserved_qty).max(0);
        if next_qty > avail {
            return Err(AppError::conflict(format!(
                "Only {avail} piece(s) left in stock for this size."
            )));
        }

        repo::update_cart_item_tx(&mut tx, existing.id, next_qty, None, "")
            .await
            .map_err(db_err)?;
    } else {
        if !existing.variant_is_active
            || !existing.category_is_active
            || existing.product_status != "published"
            || !existing.allow_custom_size
        {
            return Err(AppError::bad_request(
                "Custom sizing is no longer available for this item; please remove it.",
            ));
        }

        let next_measurements_json = match payload.measurements.as_ref() {
            Some(m) => {
                let normalized = validate_and_normalize_measurements(m, "measurements.")?;
                serde_json::to_value(&normalized).map_err(|_| AppError::Internal)?
            }
            None => existing
                .custom_measurements
                .clone()
                .ok_or(AppError::Internal)?,
        };

        let next_note = match payload.custom_note.as_deref() {
            Some(raw) => normalize_custom_note(Some(raw))?,
            None => existing.custom_note,
        };

        repo::update_cart_item_tx(
            &mut tx,
            existing.id,
            next_qty,
            Some(&next_measurements_json),
            &next_note,
        )
        .await
        .map_err(db_err)?;
    }

    repo::touch_cart_expiry(&mut *tx, cart_id, guest_expiry_at(now))
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    hydrate_cart(&state.db, cart_id).await
}

pub async fn remove_item(
    state: &AppState,
    owner: Option<CartOwner>,
    item_id: Uuid,
) -> Result<CartDto, AppError> {
    let now = OffsetDateTime::now_utc();
    let cart_id = resolve_active_cart_id(&state.db, owner, now)
        .await?
        .ok_or_else(|| AppError::not_found("Bag item not found."))?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let deleted = repo::delete_cart_item_for_owner_tx(&mut tx, item_id, cart_id)
        .await
        .map_err(db_err)?;
    if !deleted {
        return Err(AppError::not_found("Bag item not found."));
    }
    repo::touch_cart_expiry(&mut *tx, cart_id, guest_expiry_at(now))
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    hydrate_cart(&state.db, cart_id).await
}

pub async fn clear_cart(state: &AppState, owner: Option<CartOwner>) -> Result<CartDto, AppError> {
    let now = OffsetDateTime::now_utc();
    if let Some(cart_id) = resolve_active_cart_id(&state.db, owner, now).await? {
        repo::delete_cart_by_id(&state.db, cart_id)
            .await
            .map_err(db_err)?;
    }
    Ok(empty_cart_dto())
}

pub async fn merge_guest_cart_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    guest_token: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), AppError> {
    let Some(raw_token) = guest_token.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(());
    };
    let guest_hash = hash_session_token(raw_token);
    let Some(guest_cart) = repo::lock_cart_by_guest_hash_tx(tx, &guest_hash)
        .await
        .map_err(db_err)?
    else {
        return Ok(());
    };

    if guest_cart.expires_at <= now {
        repo::delete_cart_tx(tx, guest_cart.id)
            .await
            .map_err(db_err)?;
        return Ok(());
    }

    let next_expiry = guest_expiry_at(now);
    let Some(user_cart) = repo::lock_cart_by_user_tx(tx, user_id)
        .await
        .map_err(db_err)?
    else {
        repo::assign_guest_cart_to_user_tx(tx, guest_cart.id, user_id, next_expiry)
            .await
            .map_err(db_err)?;
        return Ok(());
    };

    let guest_items = repo::load_merge_guest_items_tx(tx, guest_cart.id)
        .await
        .map_err(db_err)?;
    let mut user_items = repo::load_merge_user_items_tx(tx, user_cart.id)
        .await
        .map_err(db_err)?;
    let mut total_user_lines = i64::try_from(user_items.len()).unwrap_or(MAX_CART_LINES);

    for guest_item in guest_items {
        if !guest_item.is_custom_size {
            if let Some(existing) = user_items
                .iter_mut()
                .find(|u| !u.is_custom_size && u.variant_id == guest_item.variant_id)
            {
                let avail = (guest_item.stock_qty - guest_item.reserved_qty).max(0);
                let max_allowed = if avail > 0 {
                    avail.max(existing.quantity).min(MAX_QTY_PER_ITEM)
                } else {
                    existing.quantity.min(MAX_QTY_PER_ITEM)
                };
                let next_qty = (existing.quantity + guest_item.quantity).min(max_allowed);
                existing.quantity = next_qty;
                repo::set_item_quantity_tx(tx, existing.id, next_qty)
                    .await
                    .map_err(db_err)?;
            } else if total_user_lines < MAX_CART_LINES {
                repo::move_item_to_cart_tx(tx, guest_item.id, user_cart.id)
                    .await
                    .map_err(db_err)?;
                total_user_lines += 1;
            }
        } else if let Some(existing) = user_items.iter_mut().find(|u| {
            u.is_custom_size
                && u.variant_id == guest_item.variant_id
                && u.custom_measurements == guest_item.custom_measurements
                && u.custom_note == guest_item.custom_note
        }) {
            let next_qty = (existing.quantity + guest_item.quantity).min(MAX_QTY_PER_ITEM);
            existing.quantity = next_qty;
            repo::set_item_quantity_tx(tx, existing.id, next_qty)
                .await
                .map_err(db_err)?;
        } else if total_user_lines < MAX_CART_LINES {
            repo::move_item_to_cart_tx(tx, guest_item.id, user_cart.id)
                .await
                .map_err(db_err)?;
            total_user_lines += 1;
        }
    }

    repo::touch_cart_expiry(&mut **tx, user_cart.id, next_expiry)
        .await
        .map_err(db_err)?;
    repo::delete_cart_tx(tx, guest_cart.id)
        .await
        .map_err(db_err)?;
    Ok(())
}

async fn hydrate_cart(pool: &PgPool, cart_id: Uuid) -> Result<CartDto, AppError> {
    let rows = repo::load_cart_items_joined(pool, cart_id)
        .await
        .map_err(db_err)?;
    if rows.is_empty() {
        return Ok(CartDto {
            id: Some(cart_id),
            ..empty_cart_dto()
        });
    }

    let mut product_ids: Vec<Uuid> = rows.iter().map(|r| r.product_id).collect();
    product_ids.sort();
    product_ids.dedup();

    let mut variant_ids: Vec<Uuid> = rows.iter().map(|r| r.variant_id).collect();
    variant_ids.sort();
    variant_ids.dedup();

    let since = OffsetDateTime::now_utc() - TimeDuration::days(30);
    let prev_30d = catalog_repo::fetch_prev_30d_lowest_prices(pool, &variant_ids, since)
        .await
        .map_err(db_err)?;

    let ready_media_rows = media_repo::list_ready_media_for_products(pool, &product_ids)
        .await
        .map_err(db_err)?;
    let mut media_by_product: BTreeMap<Uuid, Vec<PublicMediaDto>> = BTreeMap::new();
    for m in ready_media_rows {
        let product_id = m.product_id;
        if let Some(dto) = media_service::map_ready_row_to_public(m) {
            media_by_product.entry(product_id).or_default().push(dto);
        }
    }

    let mut items = Vec::with_capacity(rows.len());
    let mut item_count = 0_i32;
    let mut subtotal_paise = 0_i64;
    let mut has_custom_items = false;
    let mut has_unavailable_items = false;
    let mut has_ambiguous_gst_items = false;
    let mut warnings = Vec::new();

    for row in rows {
        let parsed_measurements = row
            .custom_measurements
            .map(serde_json::from_value::<CustomMeasurementsDto>)
            .transpose()
            .map_err(|err| {
                tracing::error!(error = %err, item_id = %row.id, "corrupt custom_measurements JSON");
                AppError::Internal
            })?;

        let (base_unit_price_paise, is_above_xl, custom_surcharge_paise, unit_price_paise) =
            if row.is_custom_size {
                let Some(m) = parsed_measurements.as_ref() else {
                    return Err(AppError::Internal);
                };
                let (above_xl, surcharge, total) =
                    compute_custom_pricing(row.custom_base_price_paise, m);
                (row.custom_base_price_paise, above_xl, surcharge, total)
            } else {
                (row.price_paise, false, 0, row.price_paise)
            };

        let mrp_paise = row.mrp_paise.max(unit_price_paise);
        let compare_at_price_paise = (!is_above_xl)
            .then(|| {
                compute_compare_at_price(
                    base_unit_price_paise,
                    prev_30d.get(&row.variant_id).copied(),
                )
            })
            .flatten();

        let available_stock = (row.stock_qty - row.reserved_qty).max(0);
        let mut unavailable_reason = None;
        let is_available = if row.product_status != "published" || !row.category_is_active {
            unavailable_reason = Some("This garment is no longer published.".to_owned());
            false
        } else if !row.variant_is_active {
            unavailable_reason = Some("This colourway or size has been discontinued.".to_owned());
            false
        } else if row.is_custom_size {
            if !row.allow_custom_size {
                unavailable_reason =
                    Some("Custom sizing is no longer enabled on this piece.".to_owned());
                false
            } else {
                true
            }
        } else if available_stock <= 0 {
            unavailable_reason = Some("Out of stock.".to_owned());
            false
        } else if available_stock < row.quantity {
            unavailable_reason = Some(format!(
                "Only {available_stock} piece(s) currently available."
            ));
            false
        } else {
            true
        };

        let ambiguous_gst_band = is_ambiguous_garment_price_paise(unit_price_paise);
        if ambiguous_gst_band {
            has_ambiguous_gst_items = true;
        }
        if !is_available {
            has_unavailable_items = true;
        }
        if row.is_custom_size {
            has_custom_items = true;
        }

        let line_total_paise = unit_price_paise * i64::from(row.quantity);
        item_count += row.quantity;
        subtotal_paise += line_total_paise;

        let size_label = if row.is_custom_size {
            if is_above_xl {
                "Custom (+15% Above XL)".to_owned()
            } else {
                "Custom (S–XL Fit)".to_owned()
            }
        } else {
            row.size_code
        };

        let custom_lead_time_notice = if row.is_custom_size {
            Some(format!(
                "Made to order: allow {CUSTOM_LEAD_TIME_MIN_DAYS}–{CUSTOM_LEAD_TIME_MAX_DAYS} extra business days"
            ))
        } else {
            None
        };

        let product_media = media_by_product
            .get(&row.product_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let image =
            media_service::pick_preferred_product_media(product_media, Some(&row.color_name));

        items.push(CartItemDto {
            id: row.id,
            product_id: row.product_id,
            product_slug: row.product_slug,
            product_title: row.product_title,
            category_name: row.category_name,
            variant_id: row.variant_id,
            sku: row.sku,
            color_name: row.color_name,
            color_hex: row.color_hex,
            size_label,
            is_custom_size: row.is_custom_size,
            is_above_xl,
            measurements: parsed_measurements,
            custom_note: row.custom_note,
            custom_lead_time_notice,
            quantity: row.quantity,
            base_unit_price_paise,
            custom_surcharge_paise,
            unit_price_paise,
            mrp_paise,
            compare_at_price_paise,
            line_total_paise,
            available_qty: if row.is_custom_size {
                None
            } else {
                Some(available_stock)
            },
            is_available,
            unavailable_reason,
            ambiguous_gst_band,
            image,
        });
    }

    if has_unavailable_items {
        warnings.push(
            "One or more items in your bag are out of stock or unavailable; adjust or remove them before checkout."
                .to_owned(),
        );
    }
    if has_custom_items {
        warnings.push(format!(
            "Custom-sized garments are tailored to order and require {CUSTOM_LEAD_TIME_MIN_DAYS}–{CUSTOM_LEAD_TIME_MAX_DAYS} extra business days."
        ));
    }
    if has_ambiguous_gst_items {
        warnings.push(
            "A custom-priced item sits in the GST rate review band (₹2,625.01–₹2,950); final tax handling applies at checkout."
                .to_owned(),
        );
    }

    Ok(CartDto {
        id: Some(cart_id),
        items,
        item_count,
        subtotal_paise,
        has_custom_items,
        has_unavailable_items,
        has_ambiguous_gst_items,
        custom_lead_time_days_min: CUSTOM_LEAD_TIME_MIN_DAYS,
        custom_lead_time_days_max: CUSTOM_LEAD_TIME_MAX_DAYS,
        warnings,
    })
}

pub async fn prune_expired_carts(pool: &PgPool) -> Result<u64, AppError> {
    repo::prune_expired_carts(pool, OffsetDateTime::now_utc())
        .await
        .map_err(db_err)
}

fn map_profile_row(row: repo::MeasurementProfileRow) -> CustomerMeasurementProfileDto {
    let dto = CustomMeasurementsDto {
        bust_in: row.bust_in,
        waist_in: row.waist_in,
        hip_in: row.hip_in,
        shoulder_in: row.shoulder_in,
        sleeve_length_in: row.sleeve_length_in,
        top_length_in: row.top_length_in,
        bottom_length_in: row.bottom_length_in,
    };
    let is_above_xl = measurements_exceed_xl(&dto);
    CustomerMeasurementProfileDto {
        id: row.id,
        label: row.label,
        bust_in: row.bust_in,
        waist_in: row.waist_in,
        hip_in: row.hip_in,
        shoulder_in: row.shoulder_in,
        sleeve_length_in: row.sleeve_length_in,
        top_length_in: row.top_length_in,
        bottom_length_in: row.bottom_length_in,
        is_above_xl,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub async fn list_measurement_profiles(
    state: &AppState,
    user_id: Uuid,
) -> Result<MeasurementProfilesListResponse, AppError> {
    let rows = repo::list_measurement_profiles(&state.db, user_id)
        .await
        .map_err(db_err)?;
    Ok(MeasurementProfilesListResponse {
        profiles: rows.into_iter().map(map_profile_row).collect(),
    })
}

pub async fn create_measurement_profile(
    state: &AppState,
    user_id: Uuid,
    payload: CreateMeasurementProfilePayload,
) -> Result<MeasurementProfileResponse, AppError> {
    let label = payload.label.trim().to_owned();
    let mut fields = ErrorFields::new();
    if label.is_empty() || label.chars().count() > 80 {
        push_err(&mut fields, "label", "must be between 1 and 80 characters");
    }
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let normalized = validate_and_normalize_measurements(&payload.measurements, "measurements.")?;
    let mut tx = state.db.begin().await.map_err(db_err)?;
    let count = repo::count_measurement_profiles_tx(&mut tx, user_id)
        .await
        .map_err(db_err)?;
    if count >= MAX_MEASUREMENT_PROFILES {
        return Err(AppError::bad_request(format!(
            "You can save at most {MAX_MEASUREMENT_PROFILES} measurement profiles."
        )));
    }

    let row = match repo::insert_measurement_profile_tx(
        &mut tx,
        user_id,
        &label,
        normalized.bust_in,
        normalized.waist_in,
        normalized.hip_in,
        normalized.shoulder_in,
        normalized.sleeve_length_in,
        normalized.top_length_in,
        normalized.bottom_length_in,
    )
    .await
    {
        Ok(row) => row,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::conflict(
                "A measurement profile with that label already exists.",
            ));
        }
        Err(err) => return Err(db_err(err)),
    };
    tx.commit().await.map_err(db_err)?;

    Ok(MeasurementProfileResponse {
        profile: map_profile_row(row),
    })
}

pub async fn delete_measurement_profile(
    state: &AppState,
    user_id: Uuid,
    profile_id: Uuid,
) -> Result<(), AppError> {
    let deleted = repo::delete_measurement_profile(&state.db, profile_id, user_id)
        .await
        .map_err(db_err)?;
    if !deleted {
        return Err(AppError::not_found("Measurement profile not found."));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample_xl_measurements() -> CustomMeasurementsDto {
        CustomMeasurementsDto {
            bust_in: 42.0,
            waist_in: 36.0,
            hip_in: 45.0,
            shoulder_in: 15.5,
            sleeve_length_in: 17.0,
            top_length_in: 42.0,
            bottom_length_in: 39.0,
        }
    }

    #[test]
    fn custom_pricing_charges_zero_up_to_xl_and_15_percent_above_xl() {
        let at_xl = sample_xl_measurements();
        assert_eq!(compute_custom_pricing(399_000, &at_xl), (false, 0, 399_000));

        let mut above_bust = sample_xl_measurements();
        above_bust.bust_in = 42.5;
        assert_eq!(
            compute_custom_pricing(400_000, &above_bust),
            (true, 60_000, 460_000)
        );

        let mut above_hip = sample_xl_measurements();
        above_hip.hip_in = 45.2;
        assert_eq!(
            compute_custom_pricing(399_900, &above_hip),
            (true, 59_985, 459_885)
        );
    }

    #[test]
    fn rejects_invalid_or_missing_range_measurements() {
        let mut invalid = sample_xl_measurements();
        invalid.bust_in = 12.0;
        invalid.sleeve_length_in = f64::NAN;
        let err = validate_and_normalize_measurements(&invalid, "measurements.").unwrap_err();
        if let AppError::Validation { fields, .. } = err {
            assert!(fields.contains_key("measurements.bust_in"));
            assert!(fields.contains_key("measurements.sleeve_length_in"));
        } else {
            assert!(
                matches!(err, AppError::Validation { .. }),
                "expected validation error"
            );
        }
    }
}
