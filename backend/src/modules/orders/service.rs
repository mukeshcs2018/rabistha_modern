use std::{cmp::max, collections::BTreeMap};

use ipnet::IpNet;
use serde_json::json;
use time::{Duration as TimeDuration, OffsetDateTime, UtcOffset};
use url::Url;
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        admin::service::{DEFAULT_PAGE_LIMIT, MAX_PAGE_LIMIT, decode_cursor, encode_cursor},
        auth::repo as auth_repo,
        cart::{
            dto::{CUSTOM_LEAD_TIME_MAX_DAYS, CUSTOM_LEAD_TIME_MIN_DAYS, CustomMeasurementsDto},
            service::{self as cart_service, CartOwner, compute_custom_pricing},
        },
        orders::{
            dto::{
                AdminOrderCustomerDto, AdminOrderDetailResponse, AdminOrderSummaryDto,
                AdminOrdersListResponse, AdminOrdersQuery, CancelPaidOrderPayload,
                CheckoutInitResponse, CheckoutSummaryQuery, CheckoutSummaryResponse,
                CreateCheckoutPayload, InvoiceLineItemSnapshotDto, OrderDetailDto, OrderInvoiceDto,
                OrderItemDto, OrderResponse, OrderSummaryDto, OrdersListQuery, OrdersListResponse,
                UpdateOrderStatusPayload,
            },
            repo::{
                self, AdminOrderSummaryRow, OrderInvoiceRow, OrderItemRow, OrderRow,
                OrderSummaryRow,
            },
        },
        payments::{
            dto::RazorpayCheckoutLaunchDto,
            gateway::CreateGatewayOrderRequest,
            repo::{self as payments_repo, RefundLineItemRow},
            service::{
                cancel_paid_order_and_refund, map_credit_note_row, map_payment_dto,
                map_refund_dto_with_items, notify_order_email_for_user,
            },
        },
        returns::{repo as returns_repo, service as returns_service},
        shipping::{
            dto::ShippingQuotePayload,
            repo as shipping_repo,
            service::{
                self as shipping_service, apply_free_shipping_threshold,
                compute_billable_unit_grams, compute_slab_rate_paise,
            },
        },
        tax::{
            dto::{CustomWorkTaxModeDto, ShippingTaxModeDto, SupplyTypeDto},
            repo as tax_repo,
            service::{
                SEPARATE_CUSTOM_SURCHARGE_RATE_BPS, resolve_indian_state,
                select_garment_gst_rate_bps, split_inclusive_paise,
            },
        },
        users::{repo as users_repo, service as users_service},
    },
    state::AppState,
};

const ORDER_RESERVATION_TTL_MINUTES: i64 = 15;

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "orders database operation failed");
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

fn generate_order_number(now: OffsetDateTime) -> Result<String, AppError> {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let ist = UtcOffset::from_hms(5, 30, 0).unwrap_or(UtcOffset::UTC);
    let local = now.to_offset(ist);
    let y = local.year();
    let m = local.month() as u8;
    let d = local.day();

    let mut rand_bytes = [0_u8; 8];
    getrandom::fill(&mut rand_bytes).map_err(|err| {
        tracing::error!(error = %err, "failed reading CSPRNG bytes for order number");
        AppError::Internal
    })?;
    let mut suffix = String::with_capacity(8);
    for b in rand_bytes {
        suffix.push(ALPHABET[usize::from(b) % ALPHABET.len()] as char);
    }
    Ok(format!("RBS-{y:04}{m:02}{d:02}-{suffix}"))
}

fn map_order_summary(row: OrderSummaryRow) -> OrderSummaryDto {
    OrderSummaryDto {
        id: row.id,
        order_number: row.order_number,
        status: row.status,
        currency: row.currency,
        shipping_city: row.shipping_city,
        shipping_state: row.shipping_state,
        shipping_pincode: row.shipping_pincode,
        subtotal_paise: row.subtotal_paise,
        shipping_paise: row.shipping_paise,
        total_gst_paise: row.total_gst_paise,
        grand_total_paise: row.grand_total_paise,
        item_count: row.item_count,
        invoice_number: row.invoice_number,
        expires_at: row.expires_at,
        paid_at: row.paid_at,
        created_at: row.created_at,
    }
}

fn map_order_item(
    row: OrderItemRow,
    refunded_qty: i32,
    restocked_qty: i32,
    active_return_qty: i32,
) -> OrderItemDto {
    let custom_measurements = row
        .custom_measurements
        .and_then(|v| serde_json::from_value::<CustomMeasurementsDto>(v).ok());

    OrderItemDto {
        id: row.id,
        product_id: row.product_id,
        variant_id: row.variant_id,
        product_title: row.product_title,
        product_slug: row.product_slug,
        sku: row.sku,
        color_name: row.color_name,
        size_code: row.size_code,
        hsn_code: row.hsn_code,
        generic_name: row.generic_name,
        net_quantity: row.net_quantity,
        material: row.material,
        quantity: row.quantity,
        refunded_qty,
        restocked_qty,
        active_return_qty,
        is_custom_size: row.is_custom_size,
        custom_measurements,
        custom_note: row.custom_note,
        unit_inclusive_paise: row.unit_inclusive_paise,
        line_inclusive_paise: row.line_inclusive_paise,
        taxable_value_paise: row.taxable_value_paise,
        gst_rate_bps: row.gst_rate_bps,
        cgst_paise: row.cgst_paise,
        sgst_paise: row.sgst_paise,
        igst_paise: row.igst_paise,
        total_gst_paise: row.total_gst_paise,
    }
}

fn map_invoice(row: OrderInvoiceRow) -> OrderInvoiceDto {
    let line_items =
        serde_json::from_value::<Vec<InvoiceLineItemSnapshotDto>>(row.line_items_snapshot)
            .unwrap_or_default();
    OrderInvoiceDto {
        id: row.id,
        invoice_number: row.invoice_number,
        fy_code: row.fy_code,
        issued_at: row.issued_at,
        seller_legal_name: row.seller_legal_name,
        seller_gstin: row.seller_gstin,
        seller_address: row.seller_address,
        seller_state_name: row.seller_state_name,
        seller_state_code: row.seller_state_code,
        buyer_name: row.buyer_name,
        delivery_address_text: row.delivery_address_text,
        place_of_supply_code: row.place_of_supply_code,
        supply_type: row.supply_type,
        taxable_total_paise: row.taxable_total_paise,
        cgst_paise: row.cgst_paise,
        sgst_paise: row.sgst_paise,
        igst_paise: row.igst_paise,
        total_gst_paise: row.total_gst_paise,
        grand_total_paise: row.grand_total_paise,
        line_items,
    }
}

pub async fn build_order_detail_dto(
    state: &AppState,
    order: OrderRow,
    user_email: &str,
) -> Result<OrderDetailDto, AppError> {
    let item_rows = repo::load_order_items(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let refund_totals = repo::load_order_item_refund_totals(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let totals_by_item: BTreeMap<Uuid, (i32, i32)> = refund_totals
        .into_iter()
        .map(|t| {
            (
                t.order_item_id,
                (t.refunded_qty as i32, t.restocked_qty as i32),
            )
        })
        .collect();
    let active_return_totals = returns_repo::load_active_requested_qtys(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let active_returns_by_item: BTreeMap<Uuid, i32> = active_return_totals
        .into_iter()
        .map(|t| (t.order_item_id, t.requested_qty as i32))
        .collect();
    let items = item_rows
        .into_iter()
        .map(|row| {
            let (refunded_qty, restocked_qty) =
                totals_by_item.get(&row.id).copied().unwrap_or((0, 0));
            let active_return_qty = active_returns_by_item.get(&row.id).copied().unwrap_or(0);
            map_order_item(row, refunded_qty, restocked_qty, active_return_qty)
        })
        .collect();

    let payment_rows = payments_repo::load_order_payments(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let refund_rows = payments_repo::load_order_refunds(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let refund_line_items = payments_repo::load_order_refund_line_items(&state.db, order.id)
        .await
        .map_err(db_err)?;
    let mut lines_by_refund: BTreeMap<Uuid, Vec<RefundLineItemRow>> = BTreeMap::new();
    for line in refund_line_items {
        lines_by_refund
            .entry(line.refund_id)
            .or_default()
            .push(line);
    }
    let refunds = refund_rows
        .into_iter()
        .map(|r| {
            let items = lines_by_refund.remove(&r.id).unwrap_or_default();
            map_refund_dto_with_items(r, items)
        })
        .collect();

    let invoice = repo::load_order_invoice(&state.db, order.id)
        .await
        .map_err(db_err)?
        .map(map_invoice);
    let credit_notes = repo::load_order_credit_notes(&state.db, order.id)
        .await
        .map_err(db_err)?
        .into_iter()
        .map(map_credit_note_row)
        .collect();

    let return_settings = returns_repo::load_settings(&state.db)
        .await
        .map_err(db_err)?;
    let returns = returns_repo::list_returns_for_order(&state.db, order.id)
        .await
        .map_err(db_err)?
        .into_iter()
        .map(returns_service::map_return_summary)
        .collect();

    let now = OffsetDateTime::now_utc();
    let return_eligible_until =
        returns_service::compute_return_deadline(&order, return_settings.return_window_days);
    let return_eligible_now = return_eligible_until.is_some_and(|dl| now <= dl);
    let razorpay_retry = if order.status == "pending" && order.expires_at > now {
        if let (Some(key_id), Some(rzp_order_id)) = (
            state.payment_gateway.public_key_id(),
            payment_rows.first().map(|p| p.razorpay_order_id.clone()),
        ) {
            Some(RazorpayCheckoutLaunchDto {
                key_id: key_id.to_owned(),
                razorpay_order_id: rzp_order_id,
                amount_paise: order.grand_total_paise,
                currency: order.currency.clone(),
                order_number: order.order_number.clone(),
                prefill_name: order.shipping_recipient_name.clone(),
                prefill_email: user_email.to_owned(),
                prefill_contact: order.shipping_phone.clone(),
            })
        } else {
            None
        }
    } else {
        None
    };

    Ok(OrderDetailDto {
        id: order.id,
        order_number: order.order_number,
        status: order.status,
        currency: order.currency,
        shipping_recipient_name: order.shipping_recipient_name,
        shipping_phone: order.shipping_phone,
        shipping_line1: order.shipping_line1,
        shipping_line2: order.shipping_line2,
        shipping_landmark: order.shipping_landmark,
        shipping_city: order.shipping_city,
        shipping_state: order.shipping_state,
        shipping_state_code: order.shipping_state_code,
        shipping_pincode: order.shipping_pincode,
        supply_type: order.supply_type,
        shipping_zone_name: order.shipping_zone_name,
        origin_pincode: order.origin_pincode,
        delivery_days_min: order.delivery_days_min,
        delivery_days_max: order.delivery_days_max,
        has_custom_items: order.has_custom_items,
        custom_tailoring_days_min: order.custom_tailoring_days_min,
        custom_tailoring_days_max: order.custom_tailoring_days_max,
        subtotal_paise: order.subtotal_paise,
        discount_paise: order.discount_paise,
        shipping_paise: order.shipping_paise,
        shipping_taxable_paise: order.shipping_taxable_paise,
        shipping_gst_paise: order.shipping_gst_paise,
        taxable_total_paise: order.taxable_total_paise,
        cgst_paise: order.cgst_paise,
        sgst_paise: order.sgst_paise,
        igst_paise: order.igst_paise,
        total_gst_paise: order.total_gst_paise,
        grand_total_paise: order.grand_total_paise,
        tracking_carrier: order.tracking_carrier,
        tracking_number: order.tracking_number,
        tracking_url: order.tracking_url,
        cancel_reason: order.cancel_reason,
        expires_at: order.expires_at,
        paid_at: order.paid_at,
        shipped_at: order.shipped_at,
        delivered_at: order.delivered_at,
        expired_at: order.expired_at,
        cancelled_at: order.cancelled_at,
        created_at: order.created_at,
        items,
        payments: payment_rows.into_iter().map(map_payment_dto).collect(),
        refunds,
        invoice,
        credit_notes,
        return_window_days: return_settings.return_window_days,
        return_eligible_until,
        return_eligible_now,
        returns,
        razorpay_retry,
    })
}

pub async fn get_checkout_summary(
    state: &AppState,
    user_id: Uuid,
    query: CheckoutSummaryQuery,
) -> Result<CheckoutSummaryResponse, AppError> {
    let addresses_res = users_service::list_addresses(state, user_id).await?;
    let selected_addr = query
        .address_id
        .and_then(|aid| addresses_res.addresses.iter().find(|a| a.id == aid))
        .or_else(|| addresses_res.addresses.iter().find(|a| a.is_default))
        .or_else(|| addresses_res.addresses.first());

    let selected_address_id = selected_addr.map(|a| a.id);
    let pincode_for_quote = query
        .pincode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| selected_addr.map(|a| a.pincode.clone()));

    let cart_res = cart_service::get_cart(state, Some(CartOwner::User(user_id))).await?;
    let now = OffsetDateTime::now_utc();
    let pending_order = repo::find_latest_pending_order_for_user(&state.db, user_id, now)
        .await
        .map_err(db_err)?
        .map(map_order_summary);

    let (shipping, tax, tax_blocked_reason) = if cart_res.items.is_empty() {
        (None, None, None)
    } else if let Some(ref pin) = pincode_for_quote {
        let ship = shipping_service::quote_shipping(
            state,
            Some(CartOwner::User(user_id)),
            ShippingQuotePayload {
                pincode: pin.clone(),
                variant_id: None,
                quantity: None,
                is_custom_size: None,
            },
        )
        .await
        .ok();

        let (tax_res, blocked) = match crate::modules::tax::service::preview_tax(
            state,
            Some(CartOwner::User(user_id)),
            crate::modules::tax::dto::TaxPreviewPayload {
                pincode: Some(pin.clone()),
                destination_state: selected_addr.map(|a| a.state.clone()),
                variant_id: None,
                quantity: None,
                is_custom_size: None,
                per_piece_discount_paise: None,
            },
        )
        .await
        {
            Ok(val) => (Some(val), None),
            Err(AppError::Validation { message, .. }) => (None, Some(message)),
            Err(_) => (None, None),
        };
        (ship, tax_res, blocked)
    } else {
        (None, None, None)
    };

    Ok(CheckoutSummaryResponse {
        addresses: addresses_res.addresses,
        selected_address_id,
        cart: cart_res,
        shipping,
        tax,
        tax_blocked_reason,
        pending_order,
        razorpay_configured: state.payment_gateway.public_key_id().is_some(),
    })
}

struct PreparedOrderItem {
    product_id: Uuid,
    variant_id: Uuid,
    product_title: String,
    product_slug: String,
    sku: String,
    color_name: String,
    size_code: String,
    hsn_code: String,
    generic_name: String,
    net_quantity: i16,
    material: String,
    care_instructions: String,
    country_of_origin: String,
    manufacturer_details: String,
    consumer_care_contact: String,
    manufacture_month_year: String,
    quantity: i32,
    is_custom_size: bool,
    custom_measurements: Option<serde_json::Value>,
    custom_note: String,
    unit_inclusive_paise: i64,
    line_inclusive_paise: i64,
    taxable_value_paise: i64,
    gst_rate_bps: i32,
    cgst_paise: i64,
    sgst_paise: i64,
    igst_paise: i64,
    total_gst_paise: i64,
    surcharge_separate_taxable_paise: i64,
    surcharge_separate_gst_paise: i64,
}

#[allow(clippy::too_many_lines)]
pub async fn create_checkout(
    state: &AppState,
    user_id: Uuid,
    user_email: &str,
    payload: CreateCheckoutPayload,
    meta: RequestMeta,
) -> Result<(bool, CheckoutInitResponse), AppError> {
    let idempotency_key = payload.idempotency_key.trim().to_owned();
    if idempotency_key.is_empty() || idempotency_key.chars().count() > 128 {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "idempotency_key",
            "must be between 1 and 128 non-whitespace characters",
        );
        return Err(AppError::validation("Validation failed.", fields));
    }

    let Some(public_key_id) = state.payment_gateway.public_key_id() else {
        return Err(AppError::ServiceUnavailable {
            message: "Razorpay checkout is not configured yet.".to_owned(),
        });
    };

    // Fast path idempotent replay when an order already exists for (user_id, idempotency_key).
    if let Some(existing) = repo::find_order_by_idempotency(&state.db, user_id, &idempotency_key)
        .await
        .map_err(db_err)?
    {
        if existing.status == "cancelled" || existing.status == "expired" {
            return Err(AppError::conflict(
                "Previous checkout attempt was cancelled or expired; please start a fresh checkout.",
            ));
        }
        let detail = build_order_detail_dto(state, existing, user_email).await?;
        let Some(razorpay) = detail.razorpay_retry.clone() else {
            return Err(AppError::conflict(
                "This checkout session has already settled or expired.",
            ));
        };
        return Ok((
            true,
            CheckoutInitResponse {
                reused: true,
                order: detail,
                razorpay,
            },
        ));
    }

    let now = OffsetDateTime::now_utc();
    let expires_at = now + TimeDuration::minutes(ORDER_RESERVATION_TTL_MINUTES);

    let mut tx = state.db.begin().await.map_err(db_err)?;

    // Check again inside TX in case two simultaneous requests carry the same idempotency key.
    if let Some(existing) = repo::find_order_by_idempotency(&mut *tx, user_id, &idempotency_key)
        .await
        .map_err(db_err)?
    {
        tx.rollback().await.ok();
        if existing.status == "cancelled" || existing.status == "expired" {
            return Err(AppError::conflict(
                "Previous checkout attempt was cancelled or expired; please start a fresh checkout.",
            ));
        }
        let detail = build_order_detail_dto(state, existing, user_email).await?;
        let Some(razorpay) = detail.razorpay_retry.clone() else {
            return Err(AppError::conflict(
                "This checkout session has already settled or expired.",
            ));
        };
        return Ok((
            true,
            CheckoutInitResponse {
                reused: true,
                order: detail,
                razorpay,
            },
        ));
    }

    let address = users_repo::lock_address_for_user(&mut tx, user_id, payload.address_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Selected delivery address not found."))?;

    let pin_rule = shipping_repo::find_pincode_joined(&mut *tx, &address.pincode)
        .await
        .map_err(db_err)?;
    let Some(pin) = pin_rule else {
        return Err(AppError::validation(
            format!(
                "We do not currently deliver to pincode {}. Please choose a serviceable Indian address.",
                address.pincode
            ),
            ErrorFields::new(),
        ));
    };
    if !pin.zone_is_active || !pin.is_serviceable {
        let msg = if !pin.blocked_reason.trim().is_empty() {
            pin.blocked_reason
        } else {
            format!(
                "Delivery is currently unavailable to pincode {}.",
                address.pincode
            )
        };
        return Err(AppError::validation(msg, ErrorFields::new()));
    }

    let shipping_settings = shipping_repo::load_settings(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let tax_settings = tax_repo::load_settings(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let tax_rule = tax_repo::find_effective_tax_rule(&mut *tx, now)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    let custom_mode = CustomWorkTaxModeDto::parse_db(&tax_settings.custom_work_tax_mode)
        .ok_or(AppError::Internal)?;
    let shipping_tax_mode =
        ShippingTaxModeDto::parse_db(&tax_settings.shipping_tax_mode).ok_or(AppError::Internal)?;

    let dest_state = resolve_indian_state(&address.state)
        .or_else(|| {
            if !pin.state.trim().is_empty() {
                resolve_indian_state(&pin.state)
            } else {
                None
            }
        })
        .ok_or_else(|| {
            AppError::validation(
                "Delivery address state could not be mapped to an Indian GST state code.",
                ErrorFields::new(),
            )
        })?;

    let supply_type = if dest_state.code == tax_settings.seller_state_code {
        SupplyTypeDto::IntraState
    } else {
        SupplyTypeDto::InterState
    };
    let supply_type_str = match supply_type {
        SupplyTypeDto::IntraState => "intra_state",
        SupplyTypeDto::InterState => "inter_state",
        SupplyTypeDto::PendingDestination => unreachable!(),
    };

    let Some(cart_id) = repo::lock_cart_for_user(&mut tx, user_id, now)
        .await
        .map_err(db_err)?
    else {
        return Err(AppError::bad_request(
            "Your shopping bag is empty. Add at least one garment before checking out.",
        ));
    };

    let rows = repo::lock_cart_items_and_variants_tx(&mut tx, cart_id)
        .await
        .map_err(db_err)?;
    if rows.is_empty() {
        return Err(AppError::bad_request(
            "Your shopping bag is empty. Add at least one garment before checking out.",
        ));
    }

    let mut prepared_items = Vec::with_capacity(rows.len());
    let mut reserve_requests: Vec<(Uuid, i32)> = Vec::new();
    let mut subtotal_paise = 0_i64;
    let mut billable_weight_grams = 0_i64;
    let mut has_custom_items = false;
    let mut highest_garment_rate_bps = tax_rule.lower_rate_bps;

    let mut total_taxable_paise = 0_i64;
    let mut total_cgst_paise = 0_i64;
    let mut total_sgst_paise = 0_i64;
    let mut total_igst_paise = 0_i64;
    let mut total_gst_paise = 0_i64;

    for row in rows {
        if !row.variant_is_active || !row.category_is_active || row.product_status != "published" {
            return Err(AppError::conflict(format!(
                "{} is no longer available. Please remove it from your bag.",
                row.product_title
            )));
        }

        let (base_unit, surcharge_unit) = if row.is_custom_size {
            if !row.allow_custom_size {
                return Err(AppError::conflict(format!(
                    "Custom sizing is no longer enabled for {}.",
                    row.product_title
                )));
            }
            has_custom_items = true;
            let Some(ref raw_json) = row.custom_measurements else {
                return Err(AppError::Internal);
            };
            let measurements = serde_json::from_value::<CustomMeasurementsDto>(raw_json.clone())
                .map_err(|_| AppError::Internal)?;
            let (_surcharged, surcharge, _total) =
                compute_custom_pricing(row.custom_base_price_paise, &measurements);
            (row.custom_base_price_paise, surcharge)
        } else {
            let available = row.stock_qty - row.reserved_qty;
            if available < row.quantity {
                return Err(AppError::conflict(format!(
                    "Only {} piece(s) of {} ({} / {}) remain available right now.",
                    available.max(0),
                    row.product_title,
                    row.color_name,
                    row.size_code
                )));
            }
            reserve_requests.push((row.variant_id, row.quantity));
            (row.price_paise, 0)
        };

        let (garment_unit, separate_surcharge_unit) = match custom_mode {
            CustomWorkTaxModeDto::IncludedInGarment => (base_unit + surcharge_unit, 0),
            CustomWorkTaxModeDto::Separate18 => (base_unit, surcharge_unit),
        };

        let gst_rate_bps = select_garment_gst_rate_bps(
            garment_unit,
            tax_rule.threshold_taxable_paise,
            tax_rule.lower_rate_bps,
            tax_rule.upper_rate_bps,
            &row.product_title,
        )?;
        highest_garment_rate_bps = max(highest_garment_rate_bps, gst_rate_bps);

        let qty = i64::from(row.quantity);
        let garment_gross = garment_unit * qty;
        let surcharge_gross = separate_surcharge_unit * qty;
        let unit_inclusive_paise = garment_unit + separate_surcharge_unit;
        let line_inclusive_paise = garment_gross + surcharge_gross;

        let g_split = split_inclusive_paise(garment_gross, gst_rate_bps, supply_type);
        let s_split = if surcharge_gross > 0 {
            split_inclusive_paise(
                surcharge_gross,
                SEPARATE_CUSTOM_SURCHARGE_RATE_BPS,
                supply_type,
            )
        } else {
            split_inclusive_paise(0, 0, supply_type)
        };

        let line_taxable = g_split.taxable_value_paise + s_split.taxable_value_paise;
        let line_cgst = g_split.cgst_paise + s_split.cgst_paise;
        let line_sgst = g_split.sgst_paise + s_split.sgst_paise;
        let line_igst = g_split.igst_paise + s_split.igst_paise;
        let line_total_gst = g_split.total_gst_paise + s_split.total_gst_paise;

        let (_act_u, _vol_u, bill_u) = compute_billable_unit_grams(
            row.weight_grams,
            row.length_cm,
            row.width_cm,
            row.height_cm,
            shipping_settings.volumetric_divisor,
        );
        billable_weight_grams += bill_u * qty;
        subtotal_paise += line_inclusive_paise;
        total_taxable_paise += line_taxable;
        total_cgst_paise += line_cgst;
        total_sgst_paise += line_sgst;
        total_igst_paise += line_igst;
        total_gst_paise += line_total_gst;

        let item_hsn = if !row.product_hsn_code.trim().is_empty() {
            row.product_hsn_code
        } else if !tax_rule.hsn_code.trim().is_empty() {
            tax_rule.hsn_code.clone()
        } else {
            tax_settings.default_hsn_code.clone()
        };

        prepared_items.push(PreparedOrderItem {
            product_id: row.product_id,
            variant_id: row.variant_id,
            product_title: row.product_title,
            product_slug: row.product_slug,
            sku: row.sku,
            color_name: row.color_name,
            size_code: row.size_code,
            hsn_code: item_hsn,
            generic_name: row.generic_name,
            net_quantity: row.net_quantity,
            material: row.material,
            care_instructions: row.care_instructions,
            country_of_origin: row.country_of_origin,
            manufacturer_details: row.manufacturer_details,
            consumer_care_contact: row.consumer_care_contact,
            manufacture_month_year: row.manufacture_month_year,
            quantity: row.quantity,
            is_custom_size: row.is_custom_size,
            custom_measurements: row.custom_measurements,
            custom_note: row.custom_note,
            unit_inclusive_paise,
            line_inclusive_paise,
            taxable_value_paise: line_taxable,
            gst_rate_bps,
            cgst_paise: line_cgst,
            sgst_paise: line_sgst,
            igst_paise: line_igst,
            total_gst_paise: line_total_gst,
            surcharge_separate_taxable_paise: s_split.taxable_value_paise,
            surcharge_separate_gst_paise: s_split.total_gst_paise,
        });
    }

    // Reserve stock atomically inside TX1 using conditional updates (`stock_qty - reserved_qty >= qty`).
    for (variant_id, qty) in &reserve_requests {
        let reserved_ok = repo::reserve_variant_stock_tx(&mut tx, *variant_id, *qty)
            .await
            .map_err(db_err)?;
        if !reserved_ok {
            return Err(AppError::conflict(
                "One of the selected garments just sold out. Please refresh your bag.",
            ));
        }
    }

    // Compute authoritative shipping & shipping GST from DB settings.
    let base_500g = pin
        .base_500g_override_paise
        .unwrap_or(pin.zone_base_500g_paise);
    let extra_500g = pin
        .extra_500g_override_paise
        .unwrap_or(pin.zone_extra_500g_paise);
    let (_slabs, standard_rate_paise) =
        compute_slab_rate_paise(billable_weight_grams, base_500g, extra_500g);

    let effective_threshold = if shipping_settings.free_shipping_enabled {
        Some(
            pin.zone_free_threshold_paise
                .unwrap_or(shipping_settings.free_shipping_threshold_paise),
        )
    } else {
        pin.zone_free_threshold_paise
    };
    let (shipping_paise, _is_free, _remaining) =
        apply_free_shipping_threshold(standard_rate_paise, subtotal_paise, effective_threshold);

    let shipping_rate_bps = if shipping_paise <= 0 {
        0
    } else {
        match shipping_tax_mode {
            ShippingTaxModeDto::Exempt => 0,
            ShippingTaxModeDto::Flat5 => 500,
            ShippingTaxModeDto::Flat18 => 1800,
            ShippingTaxModeDto::MatchHighestGarment => highest_garment_rate_bps,
        }
    };
    let ship_split = split_inclusive_paise(shipping_paise, shipping_rate_bps, supply_type);

    total_taxable_paise += ship_split.taxable_value_paise;
    total_cgst_paise += ship_split.cgst_paise;
    total_sgst_paise += ship_split.sgst_paise;
    total_igst_paise += ship_split.igst_paise;
    total_gst_paise += ship_split.total_gst_paise;

    let grand_total_paise = subtotal_paise + shipping_paise;
    let delivery_min = pin
        .delivery_days_override_min
        .unwrap_or(pin.zone_min_delivery_days);
    let delivery_max = pin
        .delivery_days_override_max
        .unwrap_or(pin.zone_max_delivery_days);
    let custom_min = has_custom_items.then_some(CUSTOM_LEAD_TIME_MIN_DAYS);
    let custom_max = has_custom_items.then_some(CUSTOM_LEAD_TIME_MAX_DAYS);

    let order_number = generate_order_number(now)?;
    let order = match repo::insert_order_tx(
        &mut tx,
        &order_number,
        user_id,
        &idempotency_key,
        &address.recipient_name,
        &address.phone,
        &address.line1,
        address.line2.as_deref(),
        address.landmark.as_deref(),
        &address.city,
        &address.state,
        dest_state.code,
        &address.pincode,
        &tax_settings.legal_name,
        tax_settings.gstin.as_deref(),
        &tax_settings.registered_address,
        &tax_settings.seller_state_name,
        &tax_settings.seller_state_code,
        dest_state.code,
        supply_type_str,
        &pin.zone_code,
        &pin.zone_name,
        &shipping_settings.origin_pincode,
        billable_weight_grams,
        delivery_min,
        delivery_max,
        has_custom_items,
        custom_min,
        custom_max,
        subtotal_paise,
        shipping_paise,
        ship_split.taxable_value_paise,
        ship_split.total_gst_paise,
        total_taxable_paise,
        total_cgst_paise,
        total_sgst_paise,
        total_igst_paise,
        total_gst_paise,
        grand_total_paise,
        expires_at,
    )
    .await
    {
        Ok(o) => o,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::conflict(
                "Checkout request already in progress; please retry.",
            ));
        }
        Err(err) => return Err(db_err(err)),
    };

    for item in &prepared_items {
        repo::insert_order_item_tx(
            &mut tx,
            order.id,
            item.product_id,
            item.variant_id,
            &item.product_title,
            &item.product_slug,
            &item.sku,
            &item.color_name,
            &item.size_code,
            &item.hsn_code,
            &item.generic_name,
            item.net_quantity,
            &item.material,
            &item.care_instructions,
            &item.country_of_origin,
            &item.manufacturer_details,
            &item.consumer_care_contact,
            &item.manufacture_month_year,
            item.quantity,
            item.is_custom_size,
            item.custom_measurements.as_ref(),
            &item.custom_note,
            item.unit_inclusive_paise,
            item.line_inclusive_paise,
            item.taxable_value_paise,
            item.gst_rate_bps,
            item.cgst_paise,
            item.sgst_paise,
            item.igst_paise,
            item.total_gst_paise,
            item.surcharge_separate_taxable_paise,
            item.surcharge_separate_gst_paise,
        )
        .await
        .map_err(db_err)?;
    }

    for (variant_id, qty) in &reserve_requests {
        repo::insert_stock_reservation_tx(&mut tx, order.id, *variant_id, *qty, expires_at)
            .await
            .map_err(db_err)?;
    }

    let ip_net = meta.client_ip.map(IpNet::from);
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        ip_net,
        meta.request_id.as_deref(),
        "order.checkout.reserved",
        "orders",
        Some(&order.id.to_string()),
        json!({
            "order_number": order.order_number,
            "grand_total_paise": order.grand_total_paise,
            "reserved_lines": reserve_requests.len(),
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    // Step 3: Create the Razorpay order outside TX1 with the authoritative server amount.
    let gw_order = match state
        .payment_gateway
        .create_order(CreateGatewayOrderRequest {
            receipt: order.order_number.clone(),
            amount_paise: order.grand_total_paise,
            currency: order.currency.clone(),
            internal_order_id: order.id.to_string(),
        })
        .await
    {
        Ok(created) => created,
        Err(err) => {
            // Release reservation immediately if Razorpay rejects synchronous order creation.
            let _ = release_order_reservation_on_abort(
                state,
                order.id,
                "Payment gateway order creation failed",
            )
            .await;
            return Err(err);
        }
    };

    let mut pay_tx = state.db.begin().await.map_err(db_err)?;
    payments_repo::insert_payment_tx(
        &mut pay_tx,
        order.id,
        &gw_order.razorpay_order_id,
        None,
        order.grand_total_paise,
        "created",
        "",
        false,
        "",
        None,
    )
    .await
    .map_err(db_err)?;
    pay_tx.commit().await.map_err(db_err)?;

    let detail = build_order_detail_dto(state, order.clone(), user_email).await?;
    let razorpay = RazorpayCheckoutLaunchDto {
        key_id: public_key_id.to_owned(),
        razorpay_order_id: gw_order.razorpay_order_id,
        amount_paise: order.grand_total_paise,
        currency: order.currency,
        order_number: order.order_number,
        prefill_name: order.shipping_recipient_name,
        prefill_email: user_email.to_owned(),
        prefill_contact: order.shipping_phone,
    };

    Ok((
        false,
        CheckoutInitResponse {
            reused: false,
            order: detail,
            razorpay,
        },
    ))
}

async fn release_order_reservation_on_abort(
    state: &AppState,
    order_id: Uuid,
    reason: &str,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await.map_err(db_err)?;
    let Some(order) = payments_repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
    else {
        return Ok(());
    };
    if order.status != "pending" {
        return Ok(());
    }

    let reservations = payments_repo::lock_stock_reservations_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    for resv in reservations {
        if resv.status == "active" {
            payments_repo::release_reserved_variant_stock_tx(
                &mut tx,
                resv.variant_id,
                resv.quantity,
            )
            .await
            .map_err(db_err)?;
        }
    }
    payments_repo::mark_reservations_status_tx(&mut tx, order.id, "active", "released")
        .await
        .map_err(db_err)?;
    payments_repo::mark_order_cancelled_tx(&mut tx, order.id, reason)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

pub async fn cancel_pending_order_for_user(
    state: &AppState,
    user_id: Uuid,
    user_email: &str,
    order_id: Uuid,
    meta: RequestMeta,
) -> Result<OrderResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(db_err)?;
    let order = repo::lock_order_for_user(&mut tx, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    if order.status != "pending" {
        return Err(AppError::conflict(
            "Only unpaid pending orders can be cancelled.",
        ));
    }

    let existing_payments = payments_repo::load_order_payments(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    if existing_payments
        .iter()
        .any(|p| matches!(p.status.as_str(), "authorized" | "captured"))
    {
        return Err(AppError::conflict(
            "Payment is already authorized or captured for this order.",
        ));
    }

    let reservations = payments_repo::lock_stock_reservations_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    for resv in reservations {
        if resv.status == "active" {
            payments_repo::release_reserved_variant_stock_tx(
                &mut tx,
                resv.variant_id,
                resv.quantity,
            )
            .await
            .map_err(db_err)?;
        }
    }
    payments_repo::mark_reservations_status_tx(&mut tx, order.id, "active", "released")
        .await
        .map_err(db_err)?;
    payments_repo::mark_order_cancelled_tx(
        &mut tx,
        order.id,
        "Cancelled by customer before payment",
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "order.pending.cancelled",
        "orders",
        Some(&order.id.to_string()),
        json!({ "order_number": order.order_number }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    let updated = repo::find_order_for_user(&state.db, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    Ok(OrderResponse {
        order: build_order_detail_dto(state, updated, user_email).await?,
    })
}

pub async fn list_customer_orders(
    state: &AppState,
    user_id: Uuid,
    query: OrdersListQuery,
) -> Result<OrdersListResponse, AppError> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_PAGE_LIMIT}."
        )));
    }

    let (cursor_ts, cursor_id) = match query.cursor.as_deref() {
        Some(c) if !c.trim().is_empty() => {
            let (ts, id) = decode_cursor(c)?;
            (Some(ts), Some(id))
        }
        _ => (None, None),
    };

    let mut rows = repo::list_orders_for_user(&state.db, user_id, cursor_ts, cursor_id, limit + 1)
        .await
        .map_err(db_err)?;

    let has_more = rows.len() > limit as usize;
    if has_more {
        rows.truncate(limit as usize);
    }

    let next_cursor = if has_more {
        rows.last().map(|r| encode_cursor(r.created_at, r.id))
    } else {
        None
    };

    Ok(OrdersListResponse {
        items: rows.into_iter().map(map_order_summary).collect(),
        next_cursor,
    })
}

pub async fn get_customer_order_detail(
    state: &AppState,
    user_id: Uuid,
    user_email: &str,
    order_id: Uuid,
) -> Result<OrderResponse, AppError> {
    let order = repo::find_order_for_user(&state.db, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    Ok(OrderResponse {
        order: build_order_detail_dto(state, order, user_email).await?,
    })
}

fn map_admin_order_summary(row: AdminOrderSummaryRow) -> AdminOrderSummaryDto {
    AdminOrderSummaryDto {
        id: row.id,
        order_number: row.order_number,
        status: row.status,
        currency: row.currency,
        customer_id: row.customer_id,
        customer_name: row.customer_name,
        customer_email: row.customer_email,
        shipping_city: row.shipping_city,
        shipping_state: row.shipping_state,
        shipping_pincode: row.shipping_pincode,
        subtotal_paise: row.subtotal_paise,
        shipping_paise: row.shipping_paise,
        total_gst_paise: row.total_gst_paise,
        grand_total_paise: row.grand_total_paise,
        total_refunded_paise: row.total_refunded_paise,
        item_count: row.item_count,
        has_custom_items: row.has_custom_items,
        has_failed_refund: row.has_failed_refund,
        tracking_carrier: row.tracking_carrier,
        tracking_number: row.tracking_number,
        invoice_number: row.invoice_number,
        paid_at: row.paid_at,
        shipped_at: row.shipped_at,
        created_at: row.created_at,
    }
}

pub async fn list_admin_orders(
    state: &AppState,
    query: AdminOrdersQuery,
) -> Result<AdminOrdersListResponse, AppError> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_PAGE_LIMIT}."
        )));
    }

    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(st) = status
        && !matches!(
            st,
            "pending" | "paid" | "processing" | "shipped" | "delivered" | "expired" | "cancelled"
        )
    {
        return Err(AppError::bad_request("Unsupported order status filter."));
    }

    let search = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(q_str) = search
        && q_str.len() > 80
    {
        return Err(AppError::bad_request(
            "Search query must be 80 characters or fewer.",
        ));
    }

    let (cursor_ts, cursor_id) = match query.cursor.as_deref() {
        Some(c) if !c.trim().is_empty() => {
            let (ts, id) = decode_cursor(c)?;
            (Some(ts), Some(id))
        }
        _ => (None, None),
    };

    let attention_only = query.attention_only.unwrap_or(false);
    let mut rows = repo::list_admin_orders(
        &state.db,
        status,
        search,
        query.has_custom_items,
        attention_only,
        cursor_ts,
        cursor_id,
        limit + 1,
    )
    .await
    .map_err(db_err)?;

    let has_more = rows.len() > limit as usize;
    if has_more {
        rows.truncate(limit as usize);
    }
    let next_cursor = if has_more {
        rows.last().map(|r| encode_cursor(r.created_at, r.id))
    } else {
        None
    };

    let failed_refund_count = repo::count_failed_refunds(&state.db)
        .await
        .map_err(db_err)?;
    let failed_webhook_count = repo::count_failed_webhooks(&state.db)
        .await
        .map_err(db_err)?;

    Ok(AdminOrdersListResponse {
        items: rows.into_iter().map(map_admin_order_summary).collect(),
        next_cursor,
        failed_refund_count,
        failed_webhook_count,
    })
}

pub async fn get_admin_order_detail(
    state: &AppState,
    order_id: Uuid,
) -> Result<AdminOrderDetailResponse, AppError> {
    let order = repo::find_order_by_id(&state.db, order_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;
    let customer = repo::find_order_customer(&state.db, order.user_id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    let detail = build_order_detail_dto(state, order, &customer.email).await?;

    let captured_payment = detail.payments.iter().find(|p| {
        matches!(
            p.status.as_str(),
            "captured" | "refunded" | "refund_required"
        ) && p.razorpay_payment_id.is_some()
    });
    let captured_paise = captured_payment.map(|p| p.amount_paise).unwrap_or(0);
    let committed_on_primary: i64 = detail
        .refunds
        .iter()
        .filter(|r| {
            matches!(r.status.as_str(), "pending" | "processed" | "failed")
                && !r.internal_refund_key.starts_with("dup_")
                && !r.internal_refund_key.starts_with("amt_")
        })
        .map(|r| r.amount_paise)
        .sum();
    let total_refunded_paise: i64 = detail
        .refunds
        .iter()
        .filter(|r| r.status == "processed")
        .map(|r| r.amount_paise)
        .sum();
    let refundable_remaining_paise = (captured_paise - committed_on_primary).max(0);
    let committed_shipping: i64 = detail
        .refunds
        .iter()
        .filter(|r| matches!(r.status.as_str(), "pending" | "processed" | "failed"))
        .map(|r| r.shipping_refund_paise)
        .sum();
    let refundable_shipping_paise = (detail.shipping_paise - committed_shipping)
        .max(0)
        .min(refundable_remaining_paise);

    Ok(AdminOrderDetailResponse {
        order: detail,
        customer: AdminOrderCustomerDto {
            id: customer.id,
            full_name: customer.full_name,
            email: customer.email,
            is_blocked: customer.is_blocked,
        },
        captured_paise,
        total_refunded_paise,
        refundable_remaining_paise,
        refundable_shipping_paise,
    })
}

pub async fn update_admin_order_status(
    state: &AppState,
    admin_id: Uuid,
    order_id: Uuid,
    payload: UpdateOrderStatusPayload,
    meta: RequestMeta,
) -> Result<AdminOrderDetailResponse, AppError> {
    let target = payload.target_status.trim();
    if !matches!(target, "processing" | "shipped" | "delivered") {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "target_status",
            "Target status must be processing, shipped, or delivered.",
        );
        return Err(AppError::validation("Invalid order status target.", fields));
    }

    let mut clean_carrier: Option<String> = None;
    let mut clean_number: Option<String> = None;
    let mut clean_url: Option<String> = None;

    if target == "shipped" {
        let mut fields = ErrorFields::new();
        let carrier = payload.tracking_carrier.as_deref().unwrap_or("").trim();
        let number = payload.tracking_number.as_deref().unwrap_or("").trim();
        let raw_url = payload.tracking_url.as_deref().unwrap_or("").trim();

        if carrier.is_empty() || carrier.len() > 80 {
            push_err(
                &mut fields,
                "tracking_carrier",
                "Courier / carrier name is required (up to 80 characters).",
            );
        }
        if number.is_empty() || number.len() > 80 {
            push_err(
                &mut fields,
                "tracking_number",
                "AWB / tracking number is required (up to 80 characters).",
            );
        }
        if !raw_url.is_empty() {
            if raw_url.len() > 300 {
                push_err(
                    &mut fields,
                    "tracking_url",
                    "Tracking URL must be 300 characters or fewer.",
                );
            } else if let Ok(parsed) = Url::parse(raw_url)
                && parsed.scheme() == "https"
                && parsed.host_str().is_some()
            {
                clean_url = Some(raw_url.to_owned());
            } else {
                push_err(
                    &mut fields,
                    "tracking_url",
                    "Tracking URL must be a valid https:// link.",
                );
            }
        }
        if !fields.is_empty() {
            return Err(AppError::validation(
                "Invalid shipment tracking details.",
                fields,
            ));
        }

        clean_carrier = Some(carrier.to_owned());
        clean_number = Some(number.to_owned());
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let order = payments_repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    let allowed = matches!(
        (order.status.as_str(), target),
        ("paid", "processing" | "shipped") | ("processing", "shipped") | ("shipped", "delivered")
    );
    if !allowed {
        return Err(AppError::conflict(format!(
            "Cannot move order from '{}' to '{}'.",
            order.status, target
        )));
    }

    let now = OffsetDateTime::now_utc();
    let shipped_at = if target == "shipped" { Some(now) } else { None };
    let delivered_at = if target == "delivered" {
        Some(now)
    } else {
        None
    };

    repo::update_order_fulfilment_tx(
        &mut tx,
        order.id,
        target,
        clean_carrier.as_deref(),
        clean_number.as_deref(),
        clean_url.as_deref(),
        shipped_at,
        delivered_at,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "order.status.updated",
        "orders",
        Some(&order.id.to_string()),
        json!({
            "order_number": order.order_number,
            "from_status": order.status,
            "to_status": target,
            "tracking_carrier": clean_carrier,
            "tracking_number": clean_number,
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    if target == "shipped" {
        let track_line = clean_url
            .as_deref()
            .map(|u| format!(" Track here: {u}"))
            .unwrap_or_default();
        notify_order_email_for_user(
            state,
            order.user_id,
            &format!("Rabistha Order Shipped: {}", order.order_number),
            &format!(
                "Good news! Your order {} has been shipped via {} (Tracking ID: {}).{}",
                order.order_number,
                clean_carrier.as_deref().unwrap_or(""),
                clean_number.as_deref().unwrap_or(""),
                track_line
            ),
        )
        .await;
    } else if target == "delivered" {
        notify_order_email_for_user(
            state,
            order.user_id,
            &format!("Rabistha Order Delivered: {}", order.order_number),
            &format!(
                "Your order {} has been marked delivered. Thank you for wearing Rabistha.",
                order.order_number
            ),
        )
        .await;
    }

    get_admin_order_detail(state, order.id).await
}

pub async fn cancel_paid_order_for_admin(
    state: &AppState,
    admin_id: Uuid,
    order_id: Uuid,
    payload: CancelPaidOrderPayload,
    meta: RequestMeta,
) -> Result<AdminOrderDetailResponse, AppError> {
    let _ = cancel_paid_order_and_refund(
        state,
        admin_id,
        order_id,
        &payload.reason,
        payload.restock_items,
        meta,
    )
    .await?;

    get_admin_order_detail(state, order_id).await
}
