use std::collections::BTreeSet;

use ipnet::IpNet;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        auth::repo as auth_repo,
        cart::{
            dto::{CUSTOM_LEAD_TIME_MAX_DAYS, CUSTOM_LEAD_TIME_MIN_DAYS, CustomMeasurementsDto},
            repo as cart_repo,
            service::{CartOwner, compute_custom_pricing},
        },
        shipping::{
            dto::{
                AdminShippingOverviewResponse, AdminShippingQuery, BulkUpsertPincodesPayload,
                BulkUpsertPincodesResponse, CreateShippingZonePayload, PincodeRuleDto,
                PincodeRuleResponse, ShippingQuotePayload, ShippingQuoteResponse,
                ShippingSettingsDto, ShippingSettingsResponse, ShippingZoneDto,
                ShippingZoneResponse, UpdateShippingSettingsPayload, UpdateShippingZonePayload,
                UpsertPincodePayload,
            },
            repo,
        },
        users::service::is_valid_indian_pincode,
    },
    state::AppState,
};

const MAX_BULK_PINCODES: usize = 1000;

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "shipping database operation failed");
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

fn map_settings(row: repo::ShippingSettingsRow) -> ShippingSettingsDto {
    ShippingSettingsDto {
        origin_pincode: row.origin_pincode,
        origin_label: row.origin_label,
        volumetric_divisor: row.volumetric_divisor,
        free_shipping_enabled: row.free_shipping_enabled,
        free_shipping_threshold_paise: row.free_shipping_threshold_paise,
        updated_at: row.updated_at,
    }
}

fn map_zone(row: repo::ShippingRateRow) -> ShippingZoneDto {
    ShippingZoneDto {
        id: row.id,
        zone_code: row.zone_code,
        zone_name: row.zone_name,
        base_500g_paise: row.base_500g_paise,
        extra_500g_paise: row.extra_500g_paise,
        free_shipping_threshold_paise: row.free_shipping_threshold_paise,
        min_delivery_days: row.min_delivery_days,
        max_delivery_days: row.max_delivery_days,
        is_active: row.is_active,
        sort_order: row.sort_order,
        updated_at: row.updated_at,
    }
}

fn map_pincode_joined(row: repo::PincodeJoinedRow) -> PincodeRuleDto {
    PincodeRuleDto {
        pincode: row.pincode,
        city: row.city,
        state: row.state,
        zone_id: row.zone_id,
        zone_code: row.zone_code,
        zone_name: row.zone_name,
        is_serviceable: row.is_serviceable,
        blocked_reason: row.blocked_reason,
        base_500g_override_paise: row.base_500g_override_paise,
        extra_500g_override_paise: row.extra_500g_override_paise,
        delivery_days_override_min: row.delivery_days_override_min,
        delivery_days_override_max: row.delivery_days_override_max,
        updated_at: row.updated_at,
    }
}

/// Computes volumetric weight in grams (`ceil(L * W * H * 1000 / divisor)`) when dimensions are set.
#[must_use]
pub fn compute_volumetric_grams(
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
    volumetric_divisor: i32,
) -> i64 {
    let (Some(l), Some(w), Some(h)) = (length_cm, width_cm, height_cm) else {
        return 0;
    };
    if l <= 0 || w <= 0 || h <= 0 || volumetric_divisor <= 0 {
        return 0;
    }
    let cm3 = i64::from(l) * i64::from(w) * i64::from(h);
    let div = i64::from(volumetric_divisor);
    (cm3 * 1000 + div - 1) / div
}

#[must_use]
pub fn compute_billable_unit_grams(
    weight_grams: i32,
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
    volumetric_divisor: i32,
) -> (i64, i64, i64) {
    let actual = i64::from(weight_grams.max(1));
    let volumetric = compute_volumetric_grams(length_cm, width_cm, height_cm, volumetric_divisor);
    (actual, volumetric, actual.max(volumetric))
}

#[must_use]
pub fn compute_slab_rate_paise(
    billable_weight_grams: i64,
    base_500g_paise: i64,
    extra_500g_paise: i64,
) -> (i64, i64) {
    let slabs = ((billable_weight_grams.max(1) + 499) / 500).max(1);
    let rate = base_500g_paise + (slabs - 1) * extra_500g_paise;
    (slabs, rate)
}

#[must_use]
pub fn apply_free_shipping_threshold(
    standard_rate_paise: i64,
    subtotal_paise: i64,
    effective_threshold_paise: Option<i64>,
) -> (i64, bool, Option<i64>) {
    if let Some(threshold) = effective_threshold_paise {
        if subtotal_paise >= threshold {
            return (0, true, None);
        }
        return (
            standard_rate_paise,
            standard_rate_paise == 0,
            Some(threshold - subtotal_paise),
        );
    }
    (standard_rate_paise, standard_rate_paise == 0, None)
}

fn validate_pincode_or_422(raw: &str, field: &str) -> Result<String, AppError> {
    let trimmed = raw.trim().to_owned();
    if !is_valid_indian_pincode(&trimmed) {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            field,
            "must be a valid 6-digit Indian pincode starting with 1-9",
        );
        return Err(AppError::validation("Invalid Indian pincode.", fields));
    }
    Ok(trimmed)
}

struct QuoteCartInput {
    subtotal_paise: i64,
    actual_weight_grams: i64,
    volumetric_weight_grams: i64,
    billable_weight_grams: i64,
    has_custom_items: bool,
}

async fn resolve_quote_items_input(
    state: &AppState,
    owner: Option<CartOwner>,
    payload: &ShippingQuotePayload,
    volumetric_divisor: i32,
) -> Result<QuoteCartInput, AppError> {
    if let Some(variant_id) = payload.variant_id {
        let quantity = payload.quantity.unwrap_or(1);
        if !(1..=10).contains(&quantity) {
            let mut fields = ErrorFields::new();
            push_err(&mut fields, "quantity", "must be between 1 and 10");
            return Err(AppError::validation("Validation failed.", fields));
        }

        let variant = repo::load_variant_for_shipping_quote(&state.db, variant_id)
            .await
            .map_err(db_err)?
            .ok_or_else(|| AppError::not_found("Garment variant not found."))?;

        if !variant.is_active
            || !variant.category_is_active
            || variant.product_status != "published"
        {
            return Err(AppError::bad_request(
                "This garment is not currently available.",
            ));
        }

        let is_custom = payload.is_custom_size.unwrap_or(false);
        if is_custom && !variant.allow_custom_size {
            return Err(AppError::bad_request(
                "Custom sizing is not available for this garment.",
            ));
        }

        let unit_price = if is_custom {
            variant.custom_base_price_paise
        } else {
            variant.price_paise
        };
        let (actual_u, vol_u, bill_u) = compute_billable_unit_grams(
            variant.weight_grams,
            variant.length_cm,
            variant.width_cm,
            variant.height_cm,
            volumetric_divisor,
        );
        let qty = i64::from(quantity);

        return Ok(QuoteCartInput {
            subtotal_paise: unit_price * qty,
            actual_weight_grams: actual_u * qty,
            volumetric_weight_grams: vol_u * qty,
            billable_weight_grams: bill_u * qty,
            has_custom_items: is_custom,
        });
    }

    let now = OffsetDateTime::now_utc();
    let cart = match owner {
        Some(CartOwner::User(uid)) => cart_repo::find_active_cart_by_user(&state.db, uid, now)
            .await
            .map_err(db_err)?,
        Some(CartOwner::GuestHash(hash)) => {
            cart_repo::find_active_cart_by_guest_hash(&state.db, &hash, now)
                .await
                .map_err(db_err)?
        }
        None => None,
    };

    let Some(cart_row) = cart else {
        return Err(AppError::bad_request(
            "Add at least one garment to your bag or choose a product variant before checking shipping.",
        ));
    };

    let lines = repo::load_cart_shipping_lines(&state.db, cart_row.id)
        .await
        .map_err(db_err)?;
    if lines.is_empty() {
        return Err(AppError::bad_request(
            "Add at least one available garment to your bag before checking shipping.",
        ));
    }

    let mut subtotal_paise = 0_i64;
    let mut actual_weight_grams = 0_i64;
    let mut volumetric_weight_grams = 0_i64;
    let mut billable_weight_grams = 0_i64;
    let mut has_custom_items = false;

    for line in lines {
        let qty = i64::from(line.quantity);
        let unit_price = if line.is_custom_size {
            has_custom_items = true;
            let Some(raw_json) = line.custom_measurements else {
                return Err(AppError::Internal);
            };
            let measurements = serde_json::from_value::<CustomMeasurementsDto>(raw_json)
                .map_err(|_| AppError::Internal)?;
            compute_custom_pricing(line.custom_base_price_paise, &measurements).2
        } else {
            line.price_paise
        };

        let (actual_u, vol_u, bill_u) = compute_billable_unit_grams(
            line.weight_grams,
            line.length_cm,
            line.width_cm,
            line.height_cm,
            volumetric_divisor,
        );

        subtotal_paise += unit_price * qty;
        actual_weight_grams += actual_u * qty;
        volumetric_weight_grams += vol_u * qty;
        billable_weight_grams += bill_u * qty;
    }

    Ok(QuoteCartInput {
        subtotal_paise,
        actual_weight_grams,
        volumetric_weight_grams,
        billable_weight_grams,
        has_custom_items,
    })
}

pub async fn quote_shipping(
    state: &AppState,
    owner: Option<CartOwner>,
    payload: ShippingQuotePayload,
) -> Result<ShippingQuoteResponse, AppError> {
    let pincode = validate_pincode_or_422(&payload.pincode, "pincode")?;
    let settings = repo::load_settings(&state.db)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    let quote_input =
        resolve_quote_items_input(state, owner, &payload, settings.volumetric_divisor).await?;
    let found = repo::find_pincode_joined(&state.db, &pincode)
        .await
        .map_err(db_err)?;

    let Some(pin) = found else {
        return Ok(ShippingQuoteResponse {
            serviceable: false,
            pincode: pincode.clone(),
            city: None,
            state: None,
            zone_code: None,
            zone_name: None,
            origin_pincode: settings.origin_pincode,
            subtotal_paise: quote_input.subtotal_paise,
            actual_weight_grams: quote_input.actual_weight_grams,
            volumetric_weight_grams: quote_input.volumetric_weight_grams,
            billable_weight_grams: quote_input.billable_weight_grams,
            slabs_500g: ((quote_input.billable_weight_grams + 499) / 500).max(1),
            standard_rate_paise: 0,
            shipping_paise: 0,
            is_free_shipping: false,
            free_shipping_threshold_paise: None,
            free_shipping_remaining_paise: None,
            delivery_days_min: None,
            delivery_days_max: None,
            custom_tailoring_days_min: quote_input
                .has_custom_items
                .then_some(CUSTOM_LEAD_TIME_MIN_DAYS),
            custom_tailoring_days_max: quote_input
                .has_custom_items
                .then_some(CUSTOM_LEAD_TIME_MAX_DAYS),
            message: format!(
                "We do not currently deliver to pincode {pincode}. Please try another Indian pincode."
            ),
        });
    };

    if !pin.zone_is_active || !pin.is_serviceable {
        let message = if !pin.blocked_reason.trim().is_empty() {
            pin.blocked_reason.clone()
        } else {
            format!("Delivery is currently unavailable to pincode {pincode}.")
        };

        return Ok(ShippingQuoteResponse {
            serviceable: false,
            pincode,
            city: (!pin.city.is_empty()).then_some(pin.city),
            state: (!pin.state.is_empty()).then_some(pin.state),
            zone_code: Some(pin.zone_code),
            zone_name: Some(pin.zone_name),
            origin_pincode: settings.origin_pincode,
            subtotal_paise: quote_input.subtotal_paise,
            actual_weight_grams: quote_input.actual_weight_grams,
            volumetric_weight_grams: quote_input.volumetric_weight_grams,
            billable_weight_grams: quote_input.billable_weight_grams,
            slabs_500g: ((quote_input.billable_weight_grams + 499) / 500).max(1),
            standard_rate_paise: 0,
            shipping_paise: 0,
            is_free_shipping: false,
            free_shipping_threshold_paise: None,
            free_shipping_remaining_paise: None,
            delivery_days_min: None,
            delivery_days_max: None,
            custom_tailoring_days_min: quote_input
                .has_custom_items
                .then_some(CUSTOM_LEAD_TIME_MIN_DAYS),
            custom_tailoring_days_max: quote_input
                .has_custom_items
                .then_some(CUSTOM_LEAD_TIME_MAX_DAYS),
            message,
        });
    }

    let base_500g = pin
        .base_500g_override_paise
        .unwrap_or(pin.zone_base_500g_paise);
    let extra_500g = pin
        .extra_500g_override_paise
        .unwrap_or(pin.zone_extra_500g_paise);
    let (slabs_500g, standard_rate_paise) =
        compute_slab_rate_paise(quote_input.billable_weight_grams, base_500g, extra_500g);

    let effective_threshold = pin.zone_free_threshold_paise.or_else(|| {
        settings
            .free_shipping_enabled
            .then_some(settings.free_shipping_threshold_paise)
    });

    let (shipping_paise, is_free_shipping, free_shipping_remaining_paise) =
        apply_free_shipping_threshold(
            standard_rate_paise,
            quote_input.subtotal_paise,
            effective_threshold,
        );

    let min_days = pin
        .delivery_days_override_min
        .unwrap_or(pin.zone_min_delivery_days);
    let max_days = pin
        .delivery_days_override_max
        .unwrap_or(pin.zone_max_delivery_days);

    let city_state = match (pin.city.is_empty(), pin.state.is_empty()) {
        (false, false) => format!("{}, {}", pin.city, pin.state),
        (false, true) => pin.city.clone(),
        _ => pincode.clone(),
    };
    let custom_suffix = if quote_input.has_custom_items {
        format!(
            " (plus {CUSTOM_LEAD_TIME_MIN_DAYS}–{CUSTOM_LEAD_TIME_MAX_DAYS} business days custom tailoring)"
        )
    } else {
        String::new()
    };
    let rate_msg = if shipping_paise == 0 {
        "Free shipping applied".to_owned()
    } else {
        let rupees = shipping_paise / 100;
        let rem = shipping_paise % 100;
        if rem == 0 {
            format!("Shipping ₹{rupees}")
        } else {
            format!("Shipping ₹{rupees}.{rem:02}")
        }
    };

    let message = format!(
        "Delivers to {city_state} in {min_days}–{max_days} business days{custom_suffix}. {rate_msg}."
    );

    Ok(ShippingQuoteResponse {
        serviceable: true,
        pincode,
        city: (!pin.city.is_empty()).then_some(pin.city),
        state: (!pin.state.is_empty()).then_some(pin.state),
        zone_code: Some(pin.zone_code),
        zone_name: Some(pin.zone_name),
        origin_pincode: settings.origin_pincode,
        subtotal_paise: quote_input.subtotal_paise,
        actual_weight_grams: quote_input.actual_weight_grams,
        volumetric_weight_grams: quote_input.volumetric_weight_grams,
        billable_weight_grams: quote_input.billable_weight_grams,
        slabs_500g,
        standard_rate_paise,
        shipping_paise,
        is_free_shipping,
        free_shipping_threshold_paise: effective_threshold,
        free_shipping_remaining_paise,
        delivery_days_min: Some(min_days),
        delivery_days_max: Some(max_days),
        custom_tailoring_days_min: quote_input
            .has_custom_items
            .then_some(CUSTOM_LEAD_TIME_MIN_DAYS),
        custom_tailoring_days_max: quote_input
            .has_custom_items
            .then_some(CUSTOM_LEAD_TIME_MAX_DAYS),
        message,
    })
}

pub async fn get_admin_shipping_overview(
    state: &AppState,
    query: AdminShippingQuery,
) -> Result<AdminShippingOverviewResponse, AppError> {
    let settings = repo::load_settings(&state.db)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let zones = repo::list_zones(&state.db).await.map_err(db_err)?;

    let q = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    let (pincodes, total_pincodes) = repo::list_pincodes_filtered(
        &state.db,
        q.as_deref(),
        query.zone_id,
        query.serviceable,
        limit,
        offset,
    )
    .await
    .map_err(db_err)?;

    Ok(AdminShippingOverviewResponse {
        settings: map_settings(settings),
        zones: zones.into_iter().map(map_zone).collect(),
        pincodes: pincodes.into_iter().map(map_pincode_joined).collect(),
        total_pincodes,
    })
}

pub async fn update_shipping_settings(
    state: &AppState,
    actor_id: Uuid,
    payload: UpdateShippingSettingsPayload,
    meta: RequestMeta,
) -> Result<ShippingSettingsResponse, AppError> {
    let current = repo::load_settings(&state.db)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    let mut fields = ErrorFields::new();
    let origin_pincode = match payload.origin_pincode {
        Some(raw) => match validate_pincode_or_422(&raw, "origin_pincode") {
            Ok(val) => val,
            Err(AppError::Validation { fields: f, .. }) => {
                fields.extend(f);
                String::new()
            }
            Err(err) => return Err(err),
        },
        None => current.origin_pincode,
    };

    let origin_label = match payload.origin_label {
        Some(raw) => {
            let trimmed = raw.trim().to_owned();
            if trimmed.is_empty() || trimmed.chars().count() > 100 {
                push_err(&mut fields, "origin_label", "must be 1 to 100 characters");
            }
            trimmed
        }
        None => current.origin_label,
    };

    let volumetric_divisor = payload
        .volumetric_divisor
        .unwrap_or(current.volumetric_divisor);
    if !(1000..=20000).contains(&volumetric_divisor) {
        push_err(
            &mut fields,
            "volumetric_divisor",
            "must be between 1000 and 20000",
        );
    }

    let free_shipping_enabled = payload
        .free_shipping_enabled
        .unwrap_or(current.free_shipping_enabled);
    let free_shipping_threshold_paise = payload
        .free_shipping_threshold_paise
        .unwrap_or(current.free_shipping_threshold_paise);
    if free_shipping_threshold_paise < 0 {
        push_err(
            &mut fields,
            "free_shipping_threshold_paise",
            "must be zero or greater",
        );
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let updated = repo::update_settings_tx(
        &mut tx,
        &origin_pincode,
        &origin_label,
        volumetric_divisor,
        free_shipping_enabled,
        free_shipping_threshold_paise,
        actor_id,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "shipping.settings.updated",
        "shipping_settings",
        Some("1"),
        json!({
            "origin_pincode": updated.origin_pincode,
            "free_shipping_enabled": updated.free_shipping_enabled,
            "free_shipping_threshold_paise": updated.free_shipping_threshold_paise,
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(ShippingSettingsResponse {
        settings: map_settings(updated),
    })
}

fn validate_zone_fields(
    fields: &mut ErrorFields,
    zone_name: &str,
    base_500g_paise: i64,
    extra_500g_paise: i64,
    free_threshold: Option<i64>,
    min_days: i32,
    max_days: i32,
) {
    if zone_name.is_empty() || zone_name.chars().count() > 80 {
        push_err(fields, "zone_name", "must be 1 to 80 characters");
    }
    if base_500g_paise < 0 {
        push_err(fields, "base_500g_paise", "must be zero or greater");
    }
    if extra_500g_paise < 0 {
        push_err(fields, "extra_500g_paise", "must be zero or greater");
    }
    if let Some(t) = free_threshold
        && t < 0
    {
        push_err(
            fields,
            "free_shipping_threshold_paise",
            "must be zero or greater",
        );
    }
    if !(1..=30).contains(&min_days) || !(min_days..=30).contains(&max_days) {
        push_err(
            fields,
            "delivery_days",
            "min and max delivery days must be 1..=30 with max >= min",
        );
    }
}

pub async fn create_zone(
    state: &AppState,
    actor_id: Uuid,
    payload: CreateShippingZonePayload,
    meta: RequestMeta,
) -> Result<ShippingZoneResponse, AppError> {
    let mut fields = ErrorFields::new();
    let zone_code = payload.zone_code.trim().to_ascii_lowercase();
    let valid_code = (2..=32).contains(&zone_code.len())
        && zone_code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !valid_code {
        push_err(
            &mut fields,
            "zone_code",
            "must be 2-32 lowercase letters, digits, or underscores",
        );
    }

    let zone_name = payload.zone_name.trim().to_owned();
    validate_zone_fields(
        &mut fields,
        &zone_name,
        payload.base_500g_paise,
        payload.extra_500g_paise,
        payload.free_shipping_threshold_paise,
        payload.min_delivery_days,
        payload.max_delivery_days,
    );

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = match repo::insert_zone_tx(
        &mut tx,
        &zone_code,
        &zone_name,
        payload.base_500g_paise,
        payload.extra_500g_paise,
        payload.free_shipping_threshold_paise,
        payload.min_delivery_days,
        payload.max_delivery_days,
        payload.is_active.unwrap_or(true),
        payload.sort_order.unwrap_or(10),
        actor_id,
    )
    .await
    {
        Ok(r) => r,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::conflict("A zone with that code already exists."));
        }
        Err(err) => return Err(db_err(err)),
    };

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "shipping.zone.created",
        "shipping_rates",
        Some(&row.id.to_string()),
        json!({ "zone_code": row.zone_code }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(ShippingZoneResponse {
        zone: map_zone(row),
    })
}

pub async fn update_zone(
    state: &AppState,
    actor_id: Uuid,
    zone_id: Uuid,
    payload: UpdateShippingZonePayload,
    meta: RequestMeta,
) -> Result<ShippingZoneResponse, AppError> {
    let existing = repo::find_zone_by_id(&state.db, zone_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Shipping zone not found."))?;

    let zone_name = payload
        .zone_name
        .map(|s| s.trim().to_owned())
        .unwrap_or(existing.zone_name);
    let base_500g_paise = payload.base_500g_paise.unwrap_or(existing.base_500g_paise);
    let extra_500g_paise = payload
        .extra_500g_paise
        .unwrap_or(existing.extra_500g_paise);
    let free_threshold = if payload.clear_free_shipping_threshold.unwrap_or(false) {
        None
    } else {
        payload
            .free_shipping_threshold_paise
            .or(existing.free_shipping_threshold_paise)
    };
    let min_days = payload
        .min_delivery_days
        .unwrap_or(existing.min_delivery_days);
    let max_days = payload
        .max_delivery_days
        .unwrap_or(existing.max_delivery_days);
    let is_active = payload.is_active.unwrap_or(existing.is_active);
    let sort_order = payload.sort_order.unwrap_or(existing.sort_order);

    let mut fields = ErrorFields::new();
    validate_zone_fields(
        &mut fields,
        &zone_name,
        base_500g_paise,
        extra_500g_paise,
        free_threshold,
        min_days,
        max_days,
    );
    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let updated = repo::update_zone_tx(
        &mut tx,
        zone_id,
        &zone_name,
        base_500g_paise,
        extra_500g_paise,
        free_threshold,
        min_days,
        max_days,
        is_active,
        sort_order,
        actor_id,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "shipping.zone.updated",
        "shipping_rates",
        Some(&updated.id.to_string()),
        json!({
            "zone_code": updated.zone_code,
            "base_500g_paise": updated.base_500g_paise,
            "extra_500g_paise": updated.extra_500g_paise,
            "is_active": updated.is_active,
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(ShippingZoneResponse {
        zone: map_zone(updated),
    })
}

pub async fn upsert_pincode(
    state: &AppState,
    actor_id: Uuid,
    raw_pincode: String,
    payload: UpsertPincodePayload,
    meta: RequestMeta,
) -> Result<PincodeRuleResponse, AppError> {
    let pincode = validate_pincode_or_422(&raw_pincode, "pincode")?;
    let mut fields = ErrorFields::new();

    let city = payload
        .city
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let state_name = payload
        .state
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let blocked_reason = payload
        .blocked_reason
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();

    if city.chars().count() > 100 {
        push_err(&mut fields, "city", "must be 100 characters or fewer");
    }
    if state_name.chars().count() > 100 {
        push_err(&mut fields, "state", "must be 100 characters or fewer");
    }
    if blocked_reason.chars().count() > 240 {
        push_err(
            &mut fields,
            "blocked_reason",
            "must be 240 characters or fewer",
        );
    }
    if let Some(v) = payload.base_500g_override_paise
        && v < 0
    {
        push_err(
            &mut fields,
            "base_500g_override_paise",
            "must be zero or greater",
        );
    }
    if let Some(v) = payload.extra_500g_override_paise
        && v < 0
    {
        push_err(
            &mut fields,
            "extra_500g_override_paise",
            "must be zero or greater",
        );
    }
    match (
        payload.delivery_days_override_min,
        payload.delivery_days_override_max,
    ) {
        (None, None) => {}
        (Some(min_d), Some(max_d))
            if (1..=30).contains(&min_d) && (min_d..=30).contains(&max_d) => {}
        _ => {
            push_err(
                &mut fields,
                "delivery_days_override",
                "set both min and max delivery days in 1..=30 with max >= min",
            );
        }
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    if repo::find_zone_by_id(&state.db, payload.zone_id)
        .await
        .map_err(db_err)?
        .is_none()
    {
        return Err(AppError::bad_request("Referenced shipping zone not found."));
    }

    let is_serviceable = payload.is_serviceable.unwrap_or(true);
    let mut tx = state.db.begin().await.map_err(db_err)?;
    repo::upsert_pincode_tx(
        &mut tx,
        &pincode,
        &city,
        &state_name,
        payload.zone_id,
        is_serviceable,
        &blocked_reason,
        payload.base_500g_override_paise,
        payload.extra_500g_override_paise,
        payload.delivery_days_override_min,
        payload.delivery_days_override_max,
        actor_id,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "shipping.pincode.upserted",
        "pincodes",
        Some(&pincode),
        json!({
            "zone_id": payload.zone_id,
            "is_serviceable": is_serviceable,
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let row = repo::find_pincode_joined(&state.db, &pincode)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    Ok(PincodeRuleResponse {
        pincode: map_pincode_joined(row),
    })
}

pub async fn bulk_upsert_pincodes(
    state: &AppState,
    actor_id: Uuid,
    payload: BulkUpsertPincodesPayload,
    meta: RequestMeta,
) -> Result<BulkUpsertPincodesResponse, AppError> {
    if payload.entries.is_empty() || payload.entries.len() > MAX_BULK_PINCODES {
        return Err(AppError::bad_request(format!(
            "Bulk import must include between 1 and {MAX_BULK_PINCODES} pincodes."
        )));
    }

    let mut fields = ErrorFields::new();
    let mut zone_ids = BTreeSet::new();
    let mut normalized = Vec::with_capacity(payload.entries.len());

    for (idx, entry) in payload.entries.iter().enumerate() {
        let pin = entry.pincode.trim().to_owned();
        if !is_valid_indian_pincode(&pin) {
            push_err(
                &mut fields,
                &format!("entries.{idx}.pincode"),
                "must be a valid 6-digit Indian pincode",
            );
            continue;
        }
        let city = entry
            .city
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let state_name = entry
            .state
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let blocked_reason = entry
            .blocked_reason
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        if city.chars().count() > 100
            || state_name.chars().count() > 100
            || blocked_reason.chars().count() > 240
        {
            push_err(
                &mut fields,
                &format!("entries.{idx}"),
                "city/state (<= 100) or blocked_reason (<= 240) exceeds max length",
            );
            continue;
        }
        zone_ids.insert(entry.zone_id);
        normalized.push((
            pin,
            city,
            state_name,
            entry.zone_id,
            entry.is_serviceable.unwrap_or(true),
            blocked_reason,
        ));
    }

    if !fields.is_empty() {
        return Err(AppError::validation(
            "Invalid pincode batch entries.",
            fields,
        ));
    }

    for zone_id in &zone_ids {
        if repo::find_zone_by_id(&state.db, *zone_id)
            .await
            .map_err(db_err)?
            .is_none()
        {
            return Err(AppError::bad_request(format!(
                "Shipping zone {zone_id} does not exist."
            )));
        }
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    for (pin, city, state_name, zone_id, is_serviceable, blocked_reason) in &normalized {
        repo::upsert_pincode_tx(
            &mut tx,
            pin,
            city,
            state_name,
            *zone_id,
            *is_serviceable,
            blocked_reason,
            None,
            None,
            None,
            None,
            actor_id,
        )
        .await
        .map_err(db_err)?;
    }

    let imported_count = normalized.len();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "shipping.pincodes.bulk_imported",
        "pincodes",
        None,
        json!({ "imported_count": imported_count }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(BulkUpsertPincodesResponse { imported_count })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_volumetric_weight_when_larger_than_actual_and_bills_in_500g_slabs() {
        // 40 x 30 x 15 = 18_000 cm3 -> 18_000 / 5000 = 3.6 kg = 3600 g > 650 g actual
        let (actual, volumetric, billable) =
            compute_billable_unit_grams(650, Some(40), Some(30), Some(15), 5000);
        assert_eq!(actual, 650);
        assert_eq!(volumetric, 3600);
        assert_eq!(billable, 3600);

        // 3600 g -> ceil(3600 / 500) = 8 slabs => base + 7 * extra
        let (slabs, rate) = compute_slab_rate_paise(billable, 9_000, 4_500);
        assert_eq!(slabs, 8);
        assert_eq!(rate, 9_000 + 7 * 4_500);

        // Actual larger than volumetric: 1200 g vs 10x10x10/5000=200 g
        let (_, vol2, bill2) =
            compute_billable_unit_grams(1200, Some(10), Some(10), Some(10), 5000);
        assert_eq!(vol2, 200);
        assert_eq!(bill2, 1200);
    }

    #[test]
    fn applies_dynamic_and_zero_free_shipping_threshold() {
        // Launch default threshold 0 => free shipping applied cleanly
        assert_eq!(
            apply_free_shipping_threshold(12_000, 100, Some(0)),
            (0, true, None)
        );
        // Under ₹2,999 threshold => charges rate & shows remaining
        assert_eq!(
            apply_free_shipping_threshold(12_000, 200_000, Some(299_900)),
            (12_000, false, Some(99_900))
        );
        // At/above ₹2,999 threshold => free
        assert_eq!(
            apply_free_shipping_threshold(12_000, 299_900, Some(299_900)),
            (0, true, None)
        );
    }
}
