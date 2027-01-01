use std::cmp::max;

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
            dto::CustomMeasurementsDto,
            repo as cart_repo,
            service::{CartOwner, compute_custom_pricing},
        },
        shipping::{dto::ShippingQuotePayload, service as shipping_service},
        tax::{
            dto::{
                AdminTaxOverviewResponse, CreateTaxRulePayload, CustomWorkTaxModeDto,
                IndianStateCodeDto, ShippingTaxModeDto, StoreTaxSettingsDto, SupplyTypeDto,
                TaxLineBreakdownDto, TaxPreviewPayload, TaxPreviewResponse, TaxRuleDto,
                TaxRuleResponse, TaxSettingsResponse, UpdateTaxRulePayload,
                UpdateTaxSettingsPayload,
            },
            repo,
        },
        users::service::is_valid_indian_pincode,
    },
    state::AppState,
};

pub const SEPARATE_CUSTOM_SURCHARGE_RATE_BPS: i32 = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndianStateRef {
    pub code: &'static str,
    pub name: &'static str,
}

pub const INDIAN_STATES: &[IndianStateRef] = &[
    IndianStateRef {
        code: "01",
        name: "Jammu & Kashmir",
    },
    IndianStateRef {
        code: "02",
        name: "Himachal Pradesh",
    },
    IndianStateRef {
        code: "03",
        name: "Punjab",
    },
    IndianStateRef {
        code: "04",
        name: "Chandigarh",
    },
    IndianStateRef {
        code: "05",
        name: "Uttarakhand",
    },
    IndianStateRef {
        code: "06",
        name: "Haryana",
    },
    IndianStateRef {
        code: "07",
        name: "Delhi",
    },
    IndianStateRef {
        code: "08",
        name: "Rajasthan",
    },
    IndianStateRef {
        code: "09",
        name: "Uttar Pradesh",
    },
    IndianStateRef {
        code: "10",
        name: "Bihar",
    },
    IndianStateRef {
        code: "11",
        name: "Sikkim",
    },
    IndianStateRef {
        code: "12",
        name: "Arunachal Pradesh",
    },
    IndianStateRef {
        code: "13",
        name: "Nagaland",
    },
    IndianStateRef {
        code: "14",
        name: "Manipur",
    },
    IndianStateRef {
        code: "15",
        name: "Mizoram",
    },
    IndianStateRef {
        code: "16",
        name: "Tripura",
    },
    IndianStateRef {
        code: "17",
        name: "Meghalaya",
    },
    IndianStateRef {
        code: "18",
        name: "Assam",
    },
    IndianStateRef {
        code: "19",
        name: "West Bengal",
    },
    IndianStateRef {
        code: "20",
        name: "Jharkhand",
    },
    IndianStateRef {
        code: "21",
        name: "Odisha",
    },
    IndianStateRef {
        code: "22",
        name: "Chhattisgarh",
    },
    IndianStateRef {
        code: "23",
        name: "Madhya Pradesh",
    },
    IndianStateRef {
        code: "24",
        name: "Gujarat",
    },
    IndianStateRef {
        code: "26",
        name: "Dadra & Nagar Haveli and Daman & Diu",
    },
    IndianStateRef {
        code: "27",
        name: "Maharashtra",
    },
    IndianStateRef {
        code: "29",
        name: "Karnataka",
    },
    IndianStateRef {
        code: "30",
        name: "Goa",
    },
    IndianStateRef {
        code: "31",
        name: "Lakshadweep",
    },
    IndianStateRef {
        code: "32",
        name: "Kerala",
    },
    IndianStateRef {
        code: "33",
        name: "Tamil Nadu",
    },
    IndianStateRef {
        code: "34",
        name: "Puducherry",
    },
    IndianStateRef {
        code: "35",
        name: "Andaman & Nicobar Islands",
    },
    IndianStateRef {
        code: "36",
        name: "Telangana",
    },
    IndianStateRef {
        code: "37",
        name: "Andhra Pradesh",
    },
    IndianStateRef {
        code: "38",
        name: "Ladakh",
    },
];

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "tax database operation failed");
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

fn normalize_state_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch == '&' {
            if !prev_space {
                out.push(' ');
            }
            out.push_str("and");
            out.push(' ');
            prev_space = true;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

#[must_use]
pub fn find_indian_state_by_code(code: &str) -> Option<&'static IndianStateRef> {
    let trimmed = code.trim();
    INDIAN_STATES.iter().find(|s| s.code == trimmed)
}

#[must_use]
pub fn resolve_indian_state(raw: &str) -> Option<&'static IndianStateRef> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(by_code) = find_indian_state_by_code(trimmed) {
        return Some(by_code);
    }

    let norm = normalize_state_token(trimmed);
    for entry in INDIAN_STATES {
        if normalize_state_token(entry.name) == norm {
            return Some(entry);
        }
    }

    let mapped_code = match norm.as_str() {
        "nct of delhi" | "new delhi" => "07",
        "j and k" | "jk" | "jammu kashmir" => "01",
        "orissa" => "21",
        "pondicherry" => "34",
        "uttaranchal" => "05",
        "andaman" | "andaman and nicobar" | "andaman nicobar" => "35",
        "daman and diu" | "dadra and nagar haveli" | "dadra nagar haveli" => "26",
        "telengana" => "36",
        _ => return None,
    };
    find_indian_state_by_code(mapped_code)
}

#[must_use]
pub fn is_valid_hsn_code(raw: &str) -> bool {
    let len = raw.len();
    (4..=8).contains(&len) && raw.bytes().all(|b| b.is_ascii_digit())
}

#[must_use]
pub fn is_valid_invoice_prefix(raw: &str) -> bool {
    let len = raw.len();
    (2..=6).contains(&len)
        && raw
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

#[must_use]
pub fn is_valid_rule_code(raw: &str) -> bool {
    let len = raw.len();
    (2..=40).contains(&len)
        && raw
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[must_use]
pub fn is_valid_gstin_format(raw: &str) -> bool {
    let b = raw.as_bytes();
    if b.len() != 15 {
        return false;
    }
    b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2..7].iter().all(u8::is_ascii_uppercase)
        && b[7..11].iter().all(u8::is_ascii_digit)
        && b[11].is_ascii_uppercase()
        && (b[12].is_ascii_digit() && b[12] != b'0' || b[12].is_ascii_uppercase())
        && b[13] == b'Z'
        && (b[14].is_ascii_digit() || b[14].is_ascii_uppercase())
}

#[must_use]
pub fn compute_ambiguous_inclusive_bounds(
    threshold_taxable_paise: i64,
    lower_rate_bps: i32,
    upper_rate_bps: i32,
) -> Option<(i64, i64)> {
    if lower_rate_bps >= upper_rate_bps {
        return None;
    }
    let threshold = i128::from(threshold_taxable_paise);
    let lower_max = (threshold * (10_000 + i128::from(lower_rate_bps))) / 10_000;
    let upper_bound = (threshold * (10_000 + i128::from(upper_rate_bps))) / 10_000;
    let min_ambiguous = lower_max + 1;
    if min_ambiguous <= upper_bound {
        Some((min_ambiguous as i64, upper_bound as i64))
    } else {
        None
    }
}

pub fn select_garment_gst_rate_bps(
    per_piece_inclusive_paise: i64,
    threshold_taxable_paise: i64,
    lower_rate_bps: i32,
    upper_rate_bps: i32,
    item_label: &str,
) -> Result<i32, AppError> {
    if per_piece_inclusive_paise < 0 {
        let mut fields = ErrorFields::new();
        push_err(&mut fields, "items", "garment price must not be negative");
        return Err(AppError::validation("Invalid garment pricing.", fields));
    }

    if let Some((min_amb, max_amb)) =
        compute_ambiguous_inclusive_bounds(threshold_taxable_paise, lower_rate_bps, upper_rate_bps)
        && (min_amb..=max_amb).contains(&per_piece_inclusive_paise)
    {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "ambiguous_gst_band",
            &format!(
                "{item_label} resolves to Rs {:.2} per piece, which sits inside the ambiguous GST band (Rs {:.2}–Rs {:.2}) requiring CA confirmation.",
                per_piece_inclusive_paise as f64 / 100.0,
                min_amb as f64 / 100.0,
                max_amb as f64 / 100.0
            ),
        );
        return Err(AppError::validation(
            "One or more garments fall inside the ambiguous GST inclusive price band (Rs 2,625.01–Rs 2,950.00) and cannot proceed to checkout until updated.",
            fields,
        ));
    }

    let piece = i128::from(per_piece_inclusive_paise);
    let threshold_scaled =
        i128::from(threshold_taxable_paise) * (10_000 + i128::from(lower_rate_bps));
    if piece * 10_000 <= threshold_scaled {
        Ok(lower_rate_bps)
    } else {
        Ok(upper_rate_bps)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitInclusiveGst {
    pub taxable_value_paise: i64,
    pub total_gst_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
}

#[must_use]
pub fn split_inclusive_paise(
    gross_paise: i64,
    rate_bps: i32,
    supply_type: SupplyTypeDto,
) -> SplitInclusiveGst {
    if gross_paise <= 0 || rate_bps <= 0 {
        return SplitInclusiveGst {
            taxable_value_paise: gross_paise.max(0),
            total_gst_paise: 0,
            cgst_paise: 0,
            sgst_paise: 0,
            igst_paise: 0,
        };
    }

    let denom = 10_000 + i128::from(rate_bps);
    let taxable = ((i128::from(gross_paise) * 10_000) + (denom / 2)) / denom;
    let taxable_value_paise = taxable as i64;
    let total_gst_paise = gross_paise - taxable_value_paise;

    let (cgst_paise, sgst_paise, igst_paise) = match supply_type {
        SupplyTypeDto::IntraState => {
            let cgst = total_gst_paise / 2;
            (cgst, total_gst_paise - cgst, 0)
        }
        SupplyTypeDto::InterState => (0, 0, total_gst_paise),
        SupplyTypeDto::PendingDestination => (0, 0, 0),
    };

    SplitInclusiveGst {
        taxable_value_paise,
        total_gst_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
    }
}

fn map_settings(row: repo::StoreTaxSettingsRow) -> Result<StoreTaxSettingsDto, AppError> {
    let shipping_tax_mode =
        ShippingTaxModeDto::parse_db(&row.shipping_tax_mode).ok_or(AppError::Internal)?;
    let custom_work_tax_mode =
        CustomWorkTaxModeDto::parse_db(&row.custom_work_tax_mode).ok_or(AppError::Internal)?;
    Ok(StoreTaxSettingsDto {
        legal_name: row.legal_name,
        gstin: row.gstin,
        registered_address: row.registered_address,
        seller_state_name: row.seller_state_name,
        seller_state_code: row.seller_state_code,
        default_hsn_code: row.default_hsn_code,
        invoice_prefix: row.invoice_prefix,
        shipping_tax_mode,
        custom_work_tax_mode,
        updated_at: row.updated_at,
    })
}

fn map_rule(row: repo::TaxRuleRow) -> TaxRuleDto {
    let bounds = compute_ambiguous_inclusive_bounds(
        row.threshold_taxable_paise,
        row.lower_rate_bps,
        row.upper_rate_bps,
    );
    TaxRuleDto {
        id: row.id,
        rule_code: row.rule_code,
        title: row.title,
        hsn_code: row.hsn_code,
        threshold_taxable_paise: row.threshold_taxable_paise,
        lower_rate_bps: row.lower_rate_bps,
        upper_rate_bps: row.upper_rate_bps,
        ambiguous_inclusive_min_paise: bounds.map(|b| b.0),
        ambiguous_inclusive_max_paise: bounds.map(|b| b.1),
        effective_from: row.effective_from,
        effective_to: row.effective_to,
        is_active: row.is_active,
        updated_at: row.updated_at,
    }
}

struct TaxInputItem {
    title: String,
    sku: String,
    quantity: i32,
    is_custom_size: bool,
    base_unit_paise: i64,
    custom_surcharge_unit_paise: i64,
}

async fn resolve_tax_input_items(
    state: &AppState,
    owner: Option<CartOwner>,
    payload: &TaxPreviewPayload,
) -> Result<Vec<TaxInputItem>, AppError> {
    if let Some(variant_id) = payload.variant_id {
        let quantity = payload.quantity.unwrap_or(1);
        if !(1..=10).contains(&quantity) {
            let mut fields = ErrorFields::new();
            push_err(&mut fields, "quantity", "must be between 1 and 10");
            return Err(AppError::validation("Validation failed.", fields));
        }

        let variant = repo::load_variant_for_tax(&state.db, variant_id)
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

        return Ok(vec![TaxInputItem {
            title: variant.product_title,
            sku: variant.sku,
            quantity,
            is_custom_size: is_custom,
            base_unit_paise: if is_custom {
                variant.custom_base_price_paise
            } else {
                variant.price_paise
            },
            custom_surcharge_unit_paise: 0,
        }]);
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
            "Add at least one garment to your bag or choose a product variant before calculating GST.",
        ));
    };

    let rows = repo::load_cart_tax_lines(&state.db, cart_row.id)
        .await
        .map_err(db_err)?;
    if rows.is_empty() {
        return Err(AppError::bad_request(
            "Add at least one available garment to your bag before calculating GST.",
        ));
    }

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.is_custom_size {
            let Some(raw_json) = row.custom_measurements else {
                return Err(AppError::Internal);
            };
            let measurements = serde_json::from_value::<CustomMeasurementsDto>(raw_json)
                .map_err(|_| AppError::Internal)?;
            let (_surcharged, surcharge, _total) =
                compute_custom_pricing(row.custom_base_price_paise, &measurements);
            out.push(TaxInputItem {
                title: row.product_title,
                sku: row.sku,
                quantity: row.quantity,
                is_custom_size: true,
                base_unit_paise: row.custom_base_price_paise,
                custom_surcharge_unit_paise: surcharge,
            });
        } else {
            out.push(TaxInputItem {
                title: row.product_title,
                sku: row.sku,
                quantity: row.quantity,
                is_custom_size: false,
                base_unit_paise: row.price_paise,
                custom_surcharge_unit_paise: 0,
            });
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_lines)]
pub async fn preview_tax(
    state: &AppState,
    owner: Option<CartOwner>,
    payload: TaxPreviewPayload,
) -> Result<TaxPreviewResponse, AppError> {
    let per_piece_discount = payload.per_piece_discount_paise.unwrap_or(0);
    if per_piece_discount < 0 {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "per_piece_discount_paise",
            "must not be negative",
        );
        return Err(AppError::validation("Validation failed.", fields));
    }

    let settings_row = repo::load_settings(&state.db)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let settings = map_settings(settings_row)?;

    let now = OffsetDateTime::now_utc();
    let rule = repo::find_effective_tax_rule(&state.db, now)
        .await
        .map_err(db_err)?
        .ok_or_else(|| {
            tracing::error!("no active effective GST tax rule found in tax_rates");
            AppError::Internal
        })?;

    let items = resolve_tax_input_items(state, owner, &payload).await?;

    let mut destination_pincode: Option<String> = None;
    let mut shipping_serviceable: Option<bool> = None;
    let mut shipping_paise = 0_i64;
    let mut dest_state: Option<&'static IndianStateRef> = None;

    if let Some(raw_pin) = payload.pincode.as_deref() {
        let trimmed_pin = raw_pin.trim();
        if !trimmed_pin.is_empty() {
            if !is_valid_indian_pincode(trimmed_pin) {
                let mut fields = ErrorFields::new();
                push_err(
                    &mut fields,
                    "pincode",
                    "must be a valid 6-digit Indian pincode starting with 1-9",
                );
                return Err(AppError::validation("Invalid Indian pincode.", fields));
            }
            let quote = shipping_service::quote_shipping(
                state,
                owner,
                ShippingQuotePayload {
                    pincode: trimmed_pin.to_owned(),
                    variant_id: payload.variant_id,
                    quantity: payload.quantity,
                    is_custom_size: payload.is_custom_size,
                },
            )
            .await?;

            destination_pincode = Some(quote.pincode);
            shipping_serviceable = Some(quote.serviceable);
            if quote.serviceable {
                shipping_paise = quote.shipping_paise;
            }
            if let Some(state_name) = quote.state.as_deref() {
                dest_state = resolve_indian_state(state_name);
            }
        }
    }

    if dest_state.is_none()
        && let Some(raw_state) = payload.destination_state.as_deref()
        && !raw_state.trim().is_empty()
    {
        dest_state = Some(resolve_indian_state(raw_state).ok_or_else(|| {
            let mut fields = ErrorFields::new();
            push_err(
                &mut fields,
                "destination_state",
                "unrecognized Indian state or UT",
            );
            AppError::validation("Invalid destination state.", fields)
        })?);
    }

    let supply_type = match dest_state {
        Some(ds) if ds.code == settings.seller_state_code => SupplyTypeDto::IntraState,
        Some(_) => SupplyTypeDto::InterState,
        None => SupplyTypeDto::PendingDestination,
    };

    let hsn = if !rule.hsn_code.trim().is_empty() {
        rule.hsn_code.clone()
    } else {
        settings.default_hsn_code.clone()
    };

    let mut lines = Vec::with_capacity(items.len());
    let mut garments_inclusive_paise = 0_i64;
    let mut total_taxable_paise = 0_i64;
    let mut total_cgst_paise = 0_i64;
    let mut total_sgst_paise = 0_i64;
    let mut total_igst_paise = 0_i64;
    let mut total_gst_paise = 0_i64;
    let mut highest_garment_rate_bps = rule.lower_rate_bps;

    for item in items {
        let qty = i64::from(item.quantity);
        let (garment_unit_paise, surcharge_unit_paise) = match settings.custom_work_tax_mode {
            CustomWorkTaxModeDto::IncludedInGarment => (
                (item.base_unit_paise + item.custom_surcharge_unit_paise - per_piece_discount)
                    .max(0),
                0,
            ),
            CustomWorkTaxModeDto::Separate18 => {
                let net_base = (item.base_unit_paise - per_piece_discount).max(0);
                (net_base, item.custom_surcharge_unit_paise.max(0))
            }
        };

        let gst_rate_bps = select_garment_gst_rate_bps(
            garment_unit_paise,
            rule.threshold_taxable_paise,
            rule.lower_rate_bps,
            rule.upper_rate_bps,
            &item.title,
        )?;
        highest_garment_rate_bps = max(highest_garment_rate_bps, gst_rate_bps);

        let garment_line_gross = garment_unit_paise * qty;
        let surcharge_line_gross = surcharge_unit_paise * qty;
        let unit_inclusive_paise = garment_unit_paise + surcharge_unit_paise;
        let line_inclusive_paise = garment_line_gross + surcharge_line_gross;

        let garment_split = split_inclusive_paise(garment_line_gross, gst_rate_bps, supply_type);
        let surcharge_split = if surcharge_line_gross > 0 {
            split_inclusive_paise(
                surcharge_line_gross,
                SEPARATE_CUSTOM_SURCHARGE_RATE_BPS,
                supply_type,
            )
        } else {
            split_inclusive_paise(0, 0, supply_type)
        };

        let line_taxable = garment_split.taxable_value_paise + surcharge_split.taxable_value_paise;
        let line_cgst = garment_split.cgst_paise + surcharge_split.cgst_paise;
        let line_sgst = garment_split.sgst_paise + surcharge_split.sgst_paise;
        let line_igst = garment_split.igst_paise + surcharge_split.igst_paise;
        let line_total_gst = garment_split.total_gst_paise + surcharge_split.total_gst_paise;

        garments_inclusive_paise += line_inclusive_paise;
        total_taxable_paise += line_taxable;
        total_cgst_paise += line_cgst;
        total_sgst_paise += line_sgst;
        total_igst_paise += line_igst;
        total_gst_paise += line_total_gst;

        lines.push(TaxLineBreakdownDto {
            title: item.title,
            sku: item.sku,
            hsn_code: hsn.clone(),
            quantity: item.quantity,
            is_custom_size: item.is_custom_size,
            unit_inclusive_paise,
            line_inclusive_paise,
            taxable_value_paise: line_taxable,
            gst_rate_bps,
            cgst_paise: line_cgst,
            sgst_paise: line_sgst,
            igst_paise: line_igst,
            total_gst_paise: line_total_gst,
            surcharge_separate_taxable_paise: surcharge_split.taxable_value_paise,
            surcharge_separate_gst_paise: surcharge_split.total_gst_paise,
        });
    }

    let shipping_rate_bps = if shipping_paise <= 0 {
        0
    } else {
        match settings.shipping_tax_mode {
            ShippingTaxModeDto::Exempt => 0,
            ShippingTaxModeDto::Flat5 => 500,
            ShippingTaxModeDto::Flat18 => 1800,
            ShippingTaxModeDto::MatchHighestGarment => highest_garment_rate_bps,
        }
    };
    let shipping_split = split_inclusive_paise(shipping_paise, shipping_rate_bps, supply_type);

    total_taxable_paise += shipping_split.taxable_value_paise;
    total_cgst_paise += shipping_split.cgst_paise;
    total_sgst_paise += shipping_split.sgst_paise;
    total_igst_paise += shipping_split.igst_paise;
    total_gst_paise += shipping_split.total_gst_paise;

    let grand_total_paise = garments_inclusive_paise + shipping_paise;

    let message = match supply_type {
        SupplyTypeDto::IntraState => format!(
            "Intra-state supply ({}) — split equally into CGST + SGST (inclusive in price).",
            settings.seller_state_name
        ),
        SupplyTypeDto::InterState => format!(
            "Inter-state supply ({} -> {}) — IGST applies (inclusive in price).",
            settings.seller_state_name,
            dest_state.map(|d| d.name).unwrap_or("Destination")
        ),
        SupplyTypeDto::PendingDestination => {
            "Enter a serviceable pincode to split included GST into CGST + SGST vs IGST.".to_owned()
        }
    };

    Ok(TaxPreviewResponse {
        supply_type,
        seller_state_name: settings.seller_state_name,
        seller_state_code: settings.seller_state_code,
        destination_state_name: dest_state.map(|d| d.name.to_owned()),
        destination_state_code: dest_state.map(|d| d.code.to_owned()),
        destination_pincode,
        shipping_serviceable,
        rule_code: rule.rule_code,
        shipping_tax_mode: settings.shipping_tax_mode,
        custom_work_tax_mode: settings.custom_work_tax_mode,
        lines,
        garments_inclusive_paise,
        shipping_paise,
        shipping_taxable_paise: shipping_split.taxable_value_paise,
        shipping_gst_paise: shipping_split.total_gst_paise,
        total_taxable_paise,
        total_cgst_paise,
        total_sgst_paise,
        total_igst_paise,
        total_gst_paise,
        grand_total_paise,
        message,
    })
}

pub async fn get_admin_tax_overview(
    state: &AppState,
) -> Result<AdminTaxOverviewResponse, AppError> {
    let settings_row = repo::load_settings(&state.db)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let rule_rows = repo::list_tax_rules(&state.db).await.map_err(db_err)?;

    Ok(AdminTaxOverviewResponse {
        settings: map_settings(settings_row)?,
        rules: rule_rows.into_iter().map(map_rule).collect(),
        indian_states: INDIAN_STATES
            .iter()
            .map(|s| IndianStateCodeDto {
                code: s.code.to_owned(),
                name: s.name.to_owned(),
            })
            .collect(),
    })
}

pub async fn update_tax_settings(
    state: &AppState,
    actor_user_id: Uuid,
    payload: UpdateTaxSettingsPayload,
    meta: RequestMeta,
) -> Result<TaxSettingsResponse, AppError> {
    let mut fields = ErrorFields::new();
    let legal_name = payload.legal_name.trim().to_owned();
    if legal_name.is_empty() || legal_name.chars().count() > 160 {
        push_err(
            &mut fields,
            "legal_name",
            "must be between 1 and 160 characters",
        );
    }

    let registered_address = payload.registered_address.trim().to_owned();
    if registered_address.is_empty() || registered_address.chars().count() > 300 {
        push_err(
            &mut fields,
            "registered_address",
            "must be between 1 and 300 characters",
        );
    }

    let seller_state = resolve_indian_state(&payload.seller_state_code);
    if seller_state.is_none() {
        push_err(
            &mut fields,
            "seller_state_code",
            "must be a valid 2-digit Indian GST state code",
        );
    }

    let default_hsn_code = payload.default_hsn_code.trim().to_owned();
    if !is_valid_hsn_code(&default_hsn_code) {
        push_err(&mut fields, "default_hsn_code", "must be 4 to 8 digits");
    }

    let invoice_prefix = payload.invoice_prefix.trim().to_ascii_uppercase();
    if !is_valid_invoice_prefix(&invoice_prefix) {
        push_err(
            &mut fields,
            "invoice_prefix",
            "must be 2 to 6 uppercase letters or digits",
        );
    }

    let normalized_gstin = payload
        .gstin
        .as_deref()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());

    if let Some(ref gstin) = normalized_gstin {
        if !is_valid_gstin_format(gstin) {
            push_err(
                &mut fields,
                "gstin",
                "must be a valid 15-character Indian GSTIN (e.g., 08AABCU9603R1ZM)",
            );
        } else if let Some(state_info) = seller_state
            && !gstin.starts_with(state_info.code)
        {
            push_err(
                &mut fields,
                "gstin",
                "first two digits of GSTIN must match the selected seller state code",
            );
        }
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let state_info = seller_state.ok_or(AppError::Internal)?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let updated = repo::update_settings_tx(
        &mut tx,
        &legal_name,
        normalized_gstin.as_deref(),
        &registered_address,
        state_info.name,
        state_info.code,
        &default_hsn_code,
        &invoice_prefix,
        payload.shipping_tax_mode.as_str(),
        payload.custom_work_tax_mode.as_str(),
        actor_user_id,
    )
    .await
    .map_err(db_err)?;

    let ip_net = meta.client_ip.map(IpNet::from);
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_user_id),
        ip_net,
        meta.request_id.as_deref(),
        "admin.tax.settings.updated",
        "store_tax_settings",
        Some("1"),
        json!({
            "legal_name": updated.legal_name,
            "has_gstin": updated.gstin.is_some(),
            "seller_state_code": updated.seller_state_code,
            "default_hsn_code": updated.default_hsn_code,
            "invoice_prefix": updated.invoice_prefix,
            "shipping_tax_mode": updated.shipping_tax_mode,
            "custom_work_tax_mode": updated.custom_work_tax_mode,
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;
    Ok(TaxSettingsResponse {
        settings: map_settings(updated)?,
    })
}

pub async fn create_tax_rule(
    state: &AppState,
    actor_user_id: Uuid,
    payload: CreateTaxRulePayload,
    meta: RequestMeta,
) -> Result<TaxRuleResponse, AppError> {
    let mut fields = ErrorFields::new();
    let rule_code = payload.rule_code.trim().to_ascii_lowercase();
    if !is_valid_rule_code(&rule_code) {
        push_err(
            &mut fields,
            "rule_code",
            "must be 2-40 lowercase alphanumeric or underscore characters",
        );
    }

    let title = payload.title.trim().to_owned();
    if title.is_empty() || title.chars().count() > 120 {
        push_err(&mut fields, "title", "must be between 1 and 120 characters");
    }

    let hsn_code = payload.hsn_code.trim().to_owned();
    if !is_valid_hsn_code(&hsn_code) {
        push_err(&mut fields, "hsn_code", "must be 4 to 8 digits");
    }

    if payload.threshold_taxable_paise < 0 {
        push_err(
            &mut fields,
            "threshold_taxable_paise",
            "must be zero or positive paise",
        );
    }
    if !(0..=4000).contains(&payload.lower_rate_bps) {
        push_err(
            &mut fields,
            "lower_rate_bps",
            "must be between 0 and 4000 bps (0%-40%)",
        );
    }
    if !(payload.lower_rate_bps..=4000).contains(&payload.upper_rate_bps) {
        push_err(
            &mut fields,
            "upper_rate_bps",
            "must be >= lower_rate_bps and <= 4000 bps",
        );
    }
    if let Some(eff_to) = payload.effective_to
        && eff_to <= payload.effective_from
    {
        push_err(
            &mut fields,
            "effective_to",
            "must be strictly after effective_from",
        );
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = match repo::insert_tax_rule_tx(
        &mut tx,
        &rule_code,
        &title,
        &hsn_code,
        payload.threshold_taxable_paise,
        payload.lower_rate_bps,
        payload.upper_rate_bps,
        payload.effective_from,
        payload.effective_to,
        payload.is_active,
        actor_user_id,
    )
    .await
    {
        Ok(row) => row,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::conflict(
                "A tax rule with that rule_code already exists.",
            ));
        }
        Err(err) => return Err(db_err(err)),
    };

    let ip_net = meta.client_ip.map(IpNet::from);
    let row_id = row.id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_user_id),
        ip_net,
        meta.request_id.as_deref(),
        "admin.tax.rule.created",
        "tax_rates",
        Some(&row_id),
        json!({
            "rule_code": row.rule_code,
            "hsn_code": row.hsn_code,
            "threshold_taxable_paise": row.threshold_taxable_paise,
            "lower_rate_bps": row.lower_rate_bps,
            "upper_rate_bps": row.upper_rate_bps,
            "is_active": row.is_active,
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;
    Ok(TaxRuleResponse {
        rule: map_rule(row),
    })
}

pub async fn update_tax_rule(
    state: &AppState,
    actor_user_id: Uuid,
    rule_id: Uuid,
    payload: UpdateTaxRulePayload,
    meta: RequestMeta,
) -> Result<TaxRuleResponse, AppError> {
    let existing = repo::find_rule_by_id(&state.db, rule_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Tax rule not found."))?;

    let mut fields = ErrorFields::new();
    let title = payload
        .title
        .as_deref()
        .map(|s| s.trim().to_owned())
        .unwrap_or(existing.title);
    if title.is_empty() || title.chars().count() > 120 {
        push_err(&mut fields, "title", "must be between 1 and 120 characters");
    }

    let hsn_code = payload
        .hsn_code
        .as_deref()
        .map(|s| s.trim().to_owned())
        .unwrap_or(existing.hsn_code);
    if !is_valid_hsn_code(&hsn_code) {
        push_err(&mut fields, "hsn_code", "must be 4 to 8 digits");
    }

    let threshold_taxable_paise = payload
        .threshold_taxable_paise
        .unwrap_or(existing.threshold_taxable_paise);
    if threshold_taxable_paise < 0 {
        push_err(
            &mut fields,
            "threshold_taxable_paise",
            "must be zero or positive paise",
        );
    }

    let lower_rate_bps = payload.lower_rate_bps.unwrap_or(existing.lower_rate_bps);
    let upper_rate_bps = payload.upper_rate_bps.unwrap_or(existing.upper_rate_bps);
    if !(0..=4000).contains(&lower_rate_bps) {
        push_err(
            &mut fields,
            "lower_rate_bps",
            "must be between 0 and 4000 bps (0%-40%)",
        );
    }
    if !(lower_rate_bps..=4000).contains(&upper_rate_bps) {
        push_err(
            &mut fields,
            "upper_rate_bps",
            "must be >= lower_rate_bps and <= 4000 bps",
        );
    }

    let effective_from = payload.effective_from.unwrap_or(existing.effective_from);
    let effective_to = if payload.clear_effective_to.unwrap_or(false) {
        None
    } else if payload.effective_to.is_some() {
        payload.effective_to
    } else {
        existing.effective_to
    };
    if let Some(eff_to) = effective_to
        && eff_to <= effective_from
    {
        push_err(
            &mut fields,
            "effective_to",
            "must be strictly after effective_from",
        );
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    let is_active = payload.is_active.unwrap_or(existing.is_active);
    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = repo::update_tax_rule_tx(
        &mut tx,
        rule_id,
        &title,
        &hsn_code,
        threshold_taxable_paise,
        lower_rate_bps,
        upper_rate_bps,
        effective_from,
        effective_to,
        is_active,
        actor_user_id,
    )
    .await
    .map_err(db_err)?;

    let ip_net = meta.client_ip.map(IpNet::from);
    let row_id = row.id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_user_id),
        ip_net,
        meta.request_id.as_deref(),
        "admin.tax.rule.updated",
        "tax_rates",
        Some(&row_id),
        json!({
            "rule_code": row.rule_code,
            "hsn_code": row.hsn_code,
            "threshold_taxable_paise": row.threshold_taxable_paise,
            "lower_rate_bps": row.lower_rate_bps,
            "upper_rate_bps": row.upper_rate_bps,
            "is_active": row.is_active,
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;
    Ok(TaxRuleResponse {
        rule: map_rule(row),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_band_matches_indian_garment_gst_thresholds() {
        assert_eq!(
            compute_ambiguous_inclusive_bounds(250_000, 500, 1800),
            Some((262_501, 295_000))
        );

        assert_eq!(
            select_garment_gst_rate_bps(262_500, 250_000, 500, 1800, "Linen Suit").unwrap(),
            500
        );
        assert!(select_garment_gst_rate_bps(262_501, 250_000, 500, 1800, "Linen Suit").is_err());
        assert!(select_garment_gst_rate_bps(295_000, 250_000, 500, 1800, "Linen Suit").is_err());
        assert_eq!(
            select_garment_gst_rate_bps(295_001, 250_000, 500, 1800, "Linen Suit").unwrap(),
            1800
        );
    }

    #[test]
    fn splits_intra_state_and_inter_state_gst_without_penny_drift() {
        // Rs 2,625.00 inclusive at 5%: taxable = Rs 2,500.00, tax = Rs 125.00 (CGST 62.50 + SGST 62.50)
        let intra = split_inclusive_paise(262_500, 500, SupplyTypeDto::IntraState);
        assert_eq!(intra.taxable_value_paise, 250_000);
        assert_eq!(intra.total_gst_paise, 12_500);
        assert_eq!(intra.cgst_paise, 6_250);
        assert_eq!(intra.sgst_paise, 6_250);
        assert_eq!(intra.igst_paise, 0);
        assert_eq!(
            intra.taxable_value_paise + intra.cgst_paise + intra.sgst_paise,
            262_500
        );

        // Odd paisa tax splits evenly without losing a paisa
        let odd_intra = split_inclusive_paise(199_900, 500, SupplyTypeDto::IntraState);
        assert_eq!(
            odd_intra.taxable_value_paise + odd_intra.cgst_paise + odd_intra.sgst_paise,
            199_900
        );
        assert_eq!(
            odd_intra.cgst_paise + odd_intra.sgst_paise,
            odd_intra.total_gst_paise
        );

        // Inter-state above threshold (Rs 4,600.00 inclusive at 18%)
        let inter = split_inclusive_paise(460_000, 1800, SupplyTypeDto::InterState);
        assert_eq!(inter.taxable_value_paise + inter.igst_paise, 460_000);
        assert_eq!(inter.cgst_paise, 0);
        assert_eq!(inter.sgst_paise, 0);
        assert_eq!(inter.igst_paise, inter.total_gst_paise);
    }

    #[test]
    fn validates_state_resolution_and_gstin_format() {
        assert_eq!(resolve_indian_state("Rajasthan").unwrap().code, "08");
        assert_eq!(resolve_indian_state("New Delhi").unwrap().code, "07");
        assert_eq!(
            resolve_indian_state("Andaman & Nicobar Islands")
                .unwrap()
                .code,
            "35"
        );
        assert_eq!(resolve_indian_state("Orissa").unwrap().code, "21");
        assert!(is_valid_gstin_format("08AABCU9603R1ZM"));
        assert!(!is_valid_gstin_format("08aabcu9603r1zm"));
        assert!(!is_valid_gstin_format("08ABC"));
    }
}
