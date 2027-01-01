use std::collections::BTreeMap;

use serde_json::{Value as JsonValue, json};
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    error::AppError,
    middleware::RequestMeta,
    modules::{
        auth::repo as auth_repo,
        orders::repo::{self as orders_repo, OrderRow},
        payments::{
            dto::{
                OrderPaymentDto, OrderRefundDto, PaymentVerificationResponse, VerifyPaymentPayload,
            },
            gateway::{CreateGatewayRefundRequest, GatewayPaymentInfo},
            repo::{self, PaymentRow, RefundRow},
        },
        tax::repo as tax_repo,
    },
    state::AppState,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    Captured {
        order_id: Uuid,
        order_number: String,
        invoice_number: Option<String>,
    },
    AlreadyCaptured {
        order_id: Uuid,
        order_number: String,
        invoice_number: Option<String>,
    },
    RefundQueued {
        order_id: Uuid,
        order_number: String,
        reason: String,
        refund_id: Uuid,
    },
}

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "payments database operation failed");
    AppError::Internal
}

#[must_use]
pub fn map_payment_dto(row: PaymentRow) -> OrderPaymentDto {
    OrderPaymentDto {
        id: row.id,
        razorpay_order_id: row.razorpay_order_id,
        razorpay_payment_id: row.razorpay_payment_id,
        amount_paise: row.amount_paise,
        status: row.status,
        method: row.method,
        signature_verified: row.signature_verified,
        failure_reason: row.failure_reason,
        captured_at: row.captured_at,
        created_at: row.created_at,
    }
}

#[must_use]
pub fn map_refund_dto(row: RefundRow) -> OrderRefundDto {
    OrderRefundDto {
        id: row.id,
        internal_refund_key: row.internal_refund_key,
        razorpay_refund_id: row.razorpay_refund_id,
        amount_paise: row.amount_paise,
        reason: row.reason,
        status: row.status,
        processed_at: row.processed_at,
        created_at: row.created_at,
    }
}

#[must_use]
pub fn indian_financial_year_code(utc_time: OffsetDateTime) -> String {
    let ist = UtcOffset::from_hms(5, 30, 0).unwrap_or(UtcOffset::UTC);
    let local = utc_time.to_offset(ist);
    let year = local.year();
    let month = local.month() as u8;
    let start_yy = if month >= 4 {
        year.rem_euclid(100)
    } else {
        (year - 1).rem_euclid(100)
    };
    let end_yy = (start_yy + 1).rem_euclid(100);
    format!("{start_yy:02}{end_yy:02}")
}

#[must_use]
pub fn format_invoice_number(prefix: &str, fy_code: &str, seq: i32) -> String {
    let clean_prefix = prefix.trim();
    let max_digits = 16usize.saturating_sub(clean_prefix.len() + fy_code.len() + 1);
    let pad = max_digits.clamp(1, 5);
    let formatted = format!("{clean_prefix}{fy_code}/{seq:0pad$}");
    if formatted.len() <= 16 {
        formatted
    } else {
        let compact = format!("{clean_prefix}{fy_code}/{seq}");
        compact.chars().take(16).collect()
    }
}

fn format_delivery_address(order: &OrderRow) -> String {
    let mut parts = vec![
        order.shipping_recipient_name.clone(),
        order.shipping_line1.clone(),
    ];
    if let Some(ref l2) = order.shipping_line2
        && !l2.trim().is_empty()
    {
        parts.push(l2.clone());
    }
    if let Some(ref lm) = order.shipping_landmark
        && !lm.trim().is_empty()
    {
        parts.push(lm.clone());
    }
    parts.push(format!(
        "{}, {} - {}",
        order.shipping_city, order.shipping_state, order.shipping_pincode
    ));
    parts.push(format!("Phone: {}", order.shipping_phone));
    parts.join(", ")
}

async fn issue_invoice_for_order_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    order: &OrderRow,
    issued_at: OffsetDateTime,
) -> Result<String, AppError> {
    if let Some(existing) = orders_repo::load_order_invoice(&mut **tx, order.id)
        .await
        .map_err(db_err)?
    {
        return Ok(existing.invoice_number);
    }

    let prefix = tax_repo::load_settings(&mut **tx)
        .await
        .map_err(db_err)?
        .map(|s| s.invoice_prefix)
        .unwrap_or_else(|| "RBS".to_owned());

    let fy_code = indian_financial_year_code(issued_at);
    let seq = repo::allocate_invoice_seq_tx(tx, &fy_code)
        .await
        .map_err(db_err)?;
    let invoice_number = format_invoice_number(&prefix, &fy_code, seq);

    let items = orders_repo::load_order_items(&mut **tx, order.id)
        .await
        .map_err(db_err)?;
    let items_snapshot = json!(
        items
            .iter()
            .map(|i| {
                json!({
                    "sku": i.sku,
                    "title": i.product_title,
                    "hsn_code": i.hsn_code,
                    "quantity": i.quantity,
                    "is_custom_size": i.is_custom_size,
                    "unit_inclusive_paise": i.unit_inclusive_paise,
                    "line_inclusive_paise": i.line_inclusive_paise,
                    "taxable_value_paise": i.taxable_value_paise,
                    "gst_rate_bps": i.gst_rate_bps,
                    "cgst_paise": i.cgst_paise,
                    "sgst_paise": i.sgst_paise,
                    "igst_paise": i.igst_paise,
                    "total_gst_paise": i.total_gst_paise
                })
            })
            .collect::<Vec<_>>()
    );

    let address_text = format_delivery_address(order);
    repo::insert_invoice_tx(
        tx,
        order.id,
        &fy_code,
        seq,
        &invoice_number,
        issued_at,
        &order.seller_legal_name,
        order.seller_gstin.as_deref(),
        &order.seller_address,
        &order.seller_state_name,
        &order.seller_state_code,
        &order.shipping_recipient_name,
        &address_text,
        &order.place_of_supply_code,
        &order.supply_type,
        order.taxable_total_paise,
        order.cgst_paise,
        order.sgst_paise,
        order.igst_paise,
        order.total_gst_paise,
        order.grand_total_paise,
        &items_snapshot,
    )
    .await
    .map_err(db_err)?;

    Ok(invoice_number)
}

async fn upsert_payment_record_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    order_id: Uuid,
    info: &GatewayPaymentInfo,
    target_status: &str,
    signature_verified: bool,
    captured_at: Option<OffsetDateTime>,
    reason: &str,
) -> Result<PaymentRow, AppError> {
    if let Some(existing_by_pid) =
        repo::lock_payment_by_rzp_payment_id_tx(tx, &info.razorpay_payment_id)
            .await
            .map_err(db_err)?
    {
        if existing_by_pid.order_id != order_id {
            return Err(AppError::conflict(
                "Payment ID is already linked to another order.",
            ));
        }
        return repo::update_payment_by_id_tx(
            tx,
            existing_by_pid.id,
            None,
            target_status,
            &info.method,
            signature_verified,
            reason,
            captured_at,
        )
        .await
        .map_err(db_err);
    }

    if let Some(slot) = repo::lock_pending_payment_slot_tx(tx, order_id, &info.razorpay_order_id)
        .await
        .map_err(db_err)?
    {
        return repo::update_payment_by_id_tx(
            tx,
            slot.id,
            Some(&info.razorpay_payment_id),
            target_status,
            &info.method,
            signature_verified,
            reason,
            captured_at,
        )
        .await
        .map_err(db_err);
    }

    repo::insert_payment_tx(
        tx,
        order_id,
        &info.razorpay_order_id,
        Some(&info.razorpay_payment_id),
        info.amount_paise,
        target_status,
        &info.method,
        signature_verified,
        reason,
        captured_at,
    )
    .await
    .map_err(db_err)
}

pub async fn execute_or_reconcile_refund(state: &AppState, refund: &RefundRow) {
    let Some(payment) = repo::find_payment_by_id(&state.db, refund.payment_id)
        .await
        .ok()
        .flatten()
    else {
        return;
    };
    let Some(rzp_payment_id) = payment.razorpay_payment_id.as_deref() else {
        return;
    };

    // Always inspect existing Razorpay refunds with our internal_refund_key before retrying.
    match state
        .payment_gateway
        .fetch_payment_refunds(rzp_payment_id)
        .await
    {
        Ok(existing) => {
            if let Some(matched) = existing.into_iter().find(|r| {
                r.internal_refund_key.as_deref() == Some(refund.internal_refund_key.as_str())
            }) {
                let _ =
                    repo::mark_refund_processed(&state.db, refund.id, &matched.razorpay_refund_id)
                        .await;
                return;
            }
        }
        Err(err) => {
            let _ = repo::mark_refund_failed(
                &state.db,
                refund.id,
                &format!("pre-check refunds lookup failed: {err:?}"),
            )
            .await;
            return;
        }
    }

    match state
        .payment_gateway
        .create_refund(CreateGatewayRefundRequest {
            razorpay_payment_id: rzp_payment_id.to_owned(),
            amount_paise: refund.amount_paise,
            internal_refund_key: refund.internal_refund_key.clone(),
            reason: refund.reason.clone(),
        })
        .await
    {
        Ok(created) => {
            let _ = repo::mark_refund_processed(&state.db, refund.id, &created.razorpay_refund_id)
                .await;
        }
        Err(err) => {
            let _ = repo::mark_refund_failed(
                &state.db,
                refund.id,
                &format!("gateway refund error: {err:?}"),
            )
            .await;
        }
    }
}

pub async fn process_captured_payment(
    state: &AppState,
    info: GatewayPaymentInfo,
    signature_verified: bool,
    audit_source: &str,
) -> Result<CaptureOutcome, AppError> {
    if !info.currency.eq_ignore_ascii_case("INR") {
        return Err(AppError::bad_request("Unsupported payment currency."));
    }
    if info.status != "captured" {
        return Err(AppError::bad_request("Payment is not captured."));
    }

    let Some(order_id) = repo::find_order_id_by_rzp_order_id(&state.db, &info.razorpay_order_id)
        .await
        .map_err(db_err)?
    else {
        return Err(AppError::not_found(
            "Order matching Razorpay order ID not found.",
        ));
    };

    let now = OffsetDateTime::now_utc();
    let mut tx = state.db.begin().await.map_err(db_err)?;

    let order = repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    // Check if this exact razorpay_payment_id was already handled cleanly (idempotency guard).
    if let Some(existing_pid) =
        repo::lock_payment_by_rzp_payment_id_tx(&mut tx, &info.razorpay_payment_id)
            .await
            .map_err(db_err)?
    {
        if existing_pid.order_id != order.id {
            return Err(AppError::conflict(
                "Payment ID is already linked to another order.",
            ));
        }
        if matches!(
            existing_pid.status.as_str(),
            "captured" | "refund_required" | "refunded"
        ) {
            if signature_verified && !existing_pid.signature_verified {
                let _ = repo::update_payment_by_id_tx(
                    &mut tx,
                    existing_pid.id,
                    None,
                    &existing_pid.status,
                    "",
                    true,
                    "",
                    None,
                )
                .await
                .map_err(db_err)?;
            }
            let invoice_number = orders_repo::load_order_invoice(&mut *tx, order.id)
                .await
                .map_err(db_err)?
                .map(|inv| inv.invoice_number);
            tx.commit().await.map_err(db_err)?;
            return Ok(CaptureOutcome::AlreadyCaptured {
                order_id: order.id,
                order_number: order.order_number,
                invoice_number,
            });
        }
    }

    // Amount tamper / mismatch check before fulfilling.
    if info.amount_paise != order.grand_total_paise {
        let reason = format!(
            "Captured amount mismatch (received {} paise, expected {} paise)",
            info.amount_paise, order.grand_total_paise
        );
        let payment_row = upsert_payment_record_tx(
            &mut tx,
            order.id,
            &info,
            "refund_required",
            signature_verified,
            Some(now),
            &reason,
        )
        .await?;
        let key = format!("amt_{}_{}", order.order_number, Uuid::new_v4().simple());
        let refund_row = repo::insert_refund_tx(
            &mut tx,
            &key[..key.len().min(60)],
            order.id,
            payment_row.id,
            info.amount_paise,
            &reason,
        )
        .await
        .map_err(db_err)?;
        auth_repo::insert_audit_log(
            &mut *tx,
            Some(order.user_id),
            None,
            None,
            "order.payment.amount_mismatch_refund",
            "orders",
            Some(&order.id.to_string()),
            json!({
                "source": audit_source,
                "razorpay_payment_id": info.razorpay_payment_id,
                "received_paise": info.amount_paise,
                "expected_paise": order.grand_total_paise,
            }),
        )
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;

        execute_or_reconcile_refund(state, &refund_row).await;
        return Ok(CaptureOutcome::RefundQueued {
            order_id: order.id,
            order_number: order.order_number,
            reason,
            refund_id: refund_row.id,
        });
    }

    match order.status.as_str() {
        "paid" | "processing" | "shipped" | "delivered" => {
            // Order is already paid by a different payment; refund this extra payment automatically.
            let reason = "Duplicate captured payment on an already-paid order".to_owned();
            let payment_row = upsert_payment_record_tx(
                &mut tx,
                order.id,
                &info,
                "refund_required",
                signature_verified,
                Some(now),
                &reason,
            )
            .await?;
            let key = format!("dup_{}_{}", order.order_number, Uuid::new_v4().simple());
            let refund_row = repo::insert_refund_tx(
                &mut tx,
                &key[..key.len().min(60)],
                order.id,
                payment_row.id,
                info.amount_paise,
                &reason,
            )
            .await
            .map_err(db_err)?;
            auth_repo::insert_audit_log(
                &mut *tx,
                Some(order.user_id),
                None,
                None,
                "order.payment.duplicate_refund",
                "orders",
                Some(&order.id.to_string()),
                json!({
                    "source": audit_source,
                    "razorpay_payment_id": info.razorpay_payment_id,
                }),
            )
            .await
            .map_err(db_err)?;
            tx.commit().await.map_err(db_err)?;

            execute_or_reconcile_refund(state, &refund_row).await;
            Ok(CaptureOutcome::RefundQueued {
                order_id: order.id,
                order_number: order.order_number,
                reason,
                refund_id: refund_row.id,
            })
        }
        "pending" => {
            let reservations = repo::lock_stock_reservations_tx(&mut tx, order.id)
                .await
                .map_err(db_err)?;
            for resv in reservations {
                if resv.status == "active" {
                    repo::commit_reserved_variant_stock_tx(&mut tx, resv.variant_id, resv.quantity)
                        .await
                        .map_err(db_err)?;
                }
            }
            repo::mark_reservations_status_tx(&mut tx, order.id, "active", "committed")
                .await
                .map_err(db_err)?;

            upsert_payment_record_tx(
                &mut tx,
                order.id,
                &info,
                "captured",
                signature_verified,
                Some(now),
                "",
            )
            .await?;
            repo::mark_order_paid_tx(&mut tx, order.id, now)
                .await
                .map_err(db_err)?;
            let invoice_number = issue_invoice_for_order_tx(&mut tx, &order, now).await?;
            repo::clear_user_cart_items_tx(&mut tx, order.user_id)
                .await
                .map_err(db_err)?;

            auth_repo::insert_audit_log(
                &mut *tx,
                Some(order.user_id),
                None,
                None,
                "order.payment.captured",
                "orders",
                Some(&order.id.to_string()),
                json!({
                    "source": audit_source,
                    "order_number": order.order_number,
                    "razorpay_payment_id": info.razorpay_payment_id,
                    "invoice_number": invoice_number,
                }),
            )
            .await
            .map_err(db_err)?;
            tx.commit().await.map_err(db_err)?;

            Ok(CaptureOutcome::Captured {
                order_id: order.id,
                order_number: order.order_number,
                invoice_number: Some(invoice_number),
            })
        }
        "expired" | "cancelled" => {
            // Payment arrived after reservation expiry/cancellation: recover if stock remains, else refund.
            let items = orders_repo::load_order_items(&mut *tx, order.id)
                .await
                .map_err(db_err)?;

            let mut needed_by_variant: BTreeMap<Uuid, i32> = BTreeMap::new();
            let mut missing_variant_ref = false;
            for item in &items {
                if !item.is_custom_size {
                    if let Some(vid) = item.variant_id {
                        *needed_by_variant.entry(vid).or_insert(0) += item.quantity;
                    } else {
                        missing_variant_ref = true;
                    }
                }
            }

            let variant_ids: Vec<Uuid> = needed_by_variant.keys().copied().collect();
            let mut can_re_reserve = !missing_variant_ref;
            if can_re_reserve && !variant_ids.is_empty() {
                let locked = repo::lock_order_variants_for_re_reserve_tx(&mut tx, &variant_ids)
                    .await
                    .map_err(db_err)?;
                if locked.len() != variant_ids.len() {
                    can_re_reserve = false;
                } else {
                    for row in locked {
                        let req_qty = needed_by_variant.get(&row.id).copied().unwrap_or(0);
                        let avail = row.stock_qty - row.reserved_qty;
                        if !row.is_active || row.product_status != "published" || avail < req_qty {
                            can_re_reserve = false;
                            break;
                        }
                    }
                }
            }

            if can_re_reserve {
                for (vid, qty) in &needed_by_variant {
                    let ok = repo::deduct_available_variant_stock_tx(&mut tx, *vid, *qty)
                        .await
                        .map_err(db_err)?;
                    if !ok {
                        can_re_reserve = false;
                        break;
                    }
                    repo::upsert_committed_reservation_tx(
                        &mut tx,
                        order.id,
                        *vid,
                        *qty,
                        order.expires_at,
                    )
                    .await
                    .map_err(db_err)?;
                }
            }

            if can_re_reserve {
                upsert_payment_record_tx(
                    &mut tx,
                    order.id,
                    &info,
                    "captured",
                    signature_verified,
                    Some(now),
                    "",
                )
                .await?;
                repo::mark_order_paid_tx(&mut tx, order.id, now)
                    .await
                    .map_err(db_err)?;
                let invoice_number = issue_invoice_for_order_tx(&mut tx, &order, now).await?;
                repo::clear_user_cart_items_tx(&mut tx, order.user_id)
                    .await
                    .map_err(db_err)?;
                auth_repo::insert_audit_log(
                    &mut *tx,
                    Some(order.user_id),
                    None,
                    None,
                    "order.late_payment.recovered",
                    "orders",
                    Some(&order.id.to_string()),
                    json!({
                        "source": audit_source,
                        "razorpay_payment_id": info.razorpay_payment_id,
                        "invoice_number": invoice_number,
                    }),
                )
                .await
                .map_err(db_err)?;
                tx.commit().await.map_err(db_err)?;

                return Ok(CaptureOutcome::Captured {
                    order_id: order.id,
                    order_number: order.order_number,
                    invoice_number: Some(invoice_number),
                });
            }

            let reason =
                "Late payment arrived after reservation expired and stock is no longer available"
                    .to_owned();
            let payment_row = upsert_payment_record_tx(
                &mut tx,
                order.id,
                &info,
                "refund_required",
                signature_verified,
                Some(now),
                &reason,
            )
            .await?;
            let key = format!("exp_{}_{}", order.order_number, Uuid::new_v4().simple());
            let refund_row = repo::insert_refund_tx(
                &mut tx,
                &key[..key.len().min(60)],
                order.id,
                payment_row.id,
                info.amount_paise,
                &reason,
            )
            .await
            .map_err(db_err)?;
            auth_repo::insert_audit_log(
                &mut *tx,
                Some(order.user_id),
                None,
                None,
                "order.late_payment.refund_queued",
                "orders",
                Some(&order.id.to_string()),
                json!({
                    "source": audit_source,
                    "razorpay_payment_id": info.razorpay_payment_id,
                }),
            )
            .await
            .map_err(db_err)?;
            tx.commit().await.map_err(db_err)?;

            execute_or_reconcile_refund(state, &refund_row).await;
            Ok(CaptureOutcome::RefundQueued {
                order_id: order.id,
                order_number: order.order_number,
                reason,
                refund_id: refund_row.id,
            })
        }
        other => {
            tracing::error!(order_id = %order.id, status = %other, "unexpected order status on capture");
            Err(AppError::Internal)
        }
    }
}

pub async fn record_failed_payment_attempt(
    state: &AppState,
    info: GatewayPaymentInfo,
    signature_verified: bool,
) -> Result<(), AppError> {
    let Some(order_id) = repo::find_order_id_by_rzp_order_id(&state.db, &info.razorpay_order_id)
        .await
        .map_err(db_err)?
    else {
        return Ok(());
    };

    let reason = info
        .error_description
        .clone()
        .unwrap_or_else(|| "Payment failed at Razorpay.".to_owned());

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let _order = repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?;
    let _ = upsert_payment_record_tx(
        &mut tx,
        order_id,
        &info,
        "failed",
        signature_verified,
        None,
        &reason,
    )
    .await?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

pub async fn verify_checkout_payment(
    state: &AppState,
    user_id: Uuid,
    payload: VerifyPaymentPayload,
    _meta: RequestMeta,
) -> Result<PaymentVerificationResponse, AppError> {
    let order = orders_repo::find_order_for_user(&state.db, payload.order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    let expected_order_id = repo::find_latest_razorpay_order_id(&state.db, order.id)
        .await
        .map_err(db_err)?;
    if expected_order_id.as_deref() != Some(payload.razorpay_order_id.trim()) {
        return Err(AppError::bad_request(
            "Razorpay order ID does not match this order.",
        ));
    }

    let sig_valid = state.payment_gateway.verify_checkout_signature(
        payload.razorpay_order_id.trim(),
        payload.razorpay_payment_id.trim(),
        payload.razorpay_signature.trim(),
    )?;
    if !sig_valid {
        return Err(AppError::bad_request(
            "Razorpay payment signature verification failed.",
        ));
    }

    let gw_payment = state
        .payment_gateway
        .fetch_payment(payload.razorpay_payment_id.trim())
        .await?;
    if gw_payment.razorpay_order_id != payload.razorpay_order_id.trim() {
        return Err(AppError::bad_request(
            "Payment record does not belong to this Razorpay order.",
        ));
    }

    match gw_payment.status.as_str() {
        "captured" => {
            match process_captured_payment(state, gw_payment, true, "client_verify").await? {
                CaptureOutcome::Captured {
                    order_id,
                    order_number,
                    invoice_number,
                }
                | CaptureOutcome::AlreadyCaptured {
                    order_id,
                    order_number,
                    invoice_number,
                } => Ok(PaymentVerificationResponse {
                    order_id,
                    order_number,
                    order_status: "paid".to_owned(),
                    payment_status: "captured".to_owned(),
                    confirming: false,
                    invoice_number,
                    message: "Payment confirmed. Thank you for your order.".to_owned(),
                }),
                CaptureOutcome::RefundQueued {
                    order_id,
                    order_number,
                    reason,
                    ..
                } => Ok(PaymentVerificationResponse {
                    order_id,
                    order_number,
                    order_status: order.status,
                    payment_status: "refund_required".to_owned(),
                    confirming: false,
                    invoice_number: None,
                    message: format!("{reason}. Automatic refund initiated."),
                }),
            }
        }
        "authorized" | "created" => {
            // Client signature verified; wait for authoritative Razorpay capture confirmation.
            let mut tx = state.db.begin().await.map_err(db_err)?;
            let _ = upsert_payment_record_tx(
                &mut tx,
                order.id,
                &gw_payment,
                "authorized",
                true,
                None,
                "",
            )
            .await?;
            tx.commit().await.map_err(db_err)?;

            Ok(PaymentVerificationResponse {
                order_id: order.id,
                order_number: order.order_number,
                order_status: order.status,
                payment_status: "authorized".to_owned(),
                confirming: true,
                invoice_number: None,
                message: "Confirming payment with Razorpay. Your order will update momentarily."
                    .to_owned(),
            })
        }
        "failed" => {
            let reason = gw_payment
                .error_description
                .clone()
                .unwrap_or_else(|| "Payment failed at Razorpay.".to_owned());
            record_failed_payment_attempt(state, gw_payment, true).await?;
            Ok(PaymentVerificationResponse {
                order_id: order.id,
                order_number: order.order_number,
                order_status: order.status,
                payment_status: "failed".to_owned(),
                confirming: false,
                invoice_number: None,
                message: reason,
            })
        }
        _ => Ok(PaymentVerificationResponse {
            order_id: order.id,
            order_number: order.order_number,
            order_status: order.status,
            payment_status: gw_payment.status,
            confirming: true,
            invoice_number: None,
            message: "Confirming payment with Razorpay.".to_owned(),
        }),
    }
}

pub async fn handle_razorpay_callback_redirect(
    state: &AppState,
    razorpay_order_id: Option<&str>,
    razorpay_payment_id: Option<&str>,
    razorpay_signature: Option<&str>,
) -> String {
    let Some(rzp_order_id) = razorpay_order_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return "/checkout?payment_error=missing_order".to_owned();
    };

    let Ok(Some(order_id)) = repo::find_order_id_by_rzp_order_id(&state.db, rzp_order_id).await
    else {
        return "/checkout?payment_error=unknown_order".to_owned();
    };

    let (Some(rzp_payment_id), Some(sig)) = (
        razorpay_payment_id.map(str::trim).filter(|s| !s.is_empty()),
        razorpay_signature.map(str::trim).filter(|s| !s.is_empty()),
    ) else {
        return format!("/orders/{order_id}?payment=failed");
    };

    let Ok(true) =
        state
            .payment_gateway
            .verify_checkout_signature(rzp_order_id, rzp_payment_id, sig)
    else {
        return format!("/orders/{order_id}?payment=invalid_signature");
    };

    let Ok(gw_payment) = state.payment_gateway.fetch_payment(rzp_payment_id).await else {
        return format!("/orders/{order_id}?payment=confirming");
    };
    if gw_payment.razorpay_order_id != rzp_order_id {
        return format!("/orders/{order_id}?payment=invalid_signature");
    }

    match gw_payment.status.as_str() {
        "captured" => {
            match process_captured_payment(state, gw_payment, true, "callback_redirect").await {
                Ok(CaptureOutcome::Captured { .. } | CaptureOutcome::AlreadyCaptured { .. }) => {
                    format!("/orders/{order_id}?payment=paid")
                }
                Ok(CaptureOutcome::RefundQueued { .. }) => {
                    format!("/orders/{order_id}?payment=refunded")
                }
                Err(_) => format!("/orders/{order_id}?payment=confirming"),
            }
        }
        "authorized" | "created" => {
            if let Ok(mut tx) = state.db.begin().await
                && upsert_payment_record_tx(
                    &mut tx,
                    order_id,
                    &gw_payment,
                    "authorized",
                    true,
                    None,
                    "",
                )
                .await
                .is_ok()
            {
                let _ = tx.commit().await;
            }
            format!("/orders/{order_id}?payment=confirming")
        }
        "failed" => {
            let _ = record_failed_payment_attempt(state, gw_payment, true).await;
            format!("/orders/{order_id}?payment=failed")
        }
        _ => format!("/orders/{order_id}?payment=confirming"),
    }
}

pub async fn process_webhook_event(
    state: &AppState,
    webhook_event_id: Uuid,
) -> Result<(), AppError> {
    let Some(event) = repo::find_webhook_event(&state.db, webhook_event_id)
        .await
        .map_err(db_err)?
    else {
        return Ok(());
    };
    if event.status == "processed" || event.status == "ignored" {
        return Ok(());
    }

    let result = match event.event_type.as_str() {
        "payment.captured" | "order.paid" => {
            if let Some(payment_obj) = extract_webhook_payment_entity(&event.payload) {
                if payment_obj.status == "captured" {
                    let _ = process_captured_payment(state, payment_obj, true, "webhook").await?;
                    Ok("processed")
                } else {
                    Ok("ignored")
                }
            } else {
                Err("Missing payment entity in webhook payload".to_owned())
            }
        }
        "payment.failed" => {
            if let Some(payment_obj) = extract_webhook_payment_entity(&event.payload) {
                record_failed_payment_attempt(state, payment_obj, true).await?;
                Ok("processed")
            } else {
                Err("Missing payment entity in payment.failed payload".to_owned())
            }
        }
        _ => Ok("ignored"),
    };

    match result {
        Ok(final_status) => {
            repo::mark_webhook_event_status(&state.db, event.id, final_status, "")
                .await
                .map_err(db_err)?;
            Ok(())
        }
        Err(msg) => {
            repo::mark_webhook_event_status(&state.db, event.id, "failed", &msg)
                .await
                .map_err(db_err)?;
            Err(AppError::bad_request(msg))
        }
    }
}

fn extract_webhook_payment_entity(payload: &JsonValue) -> Option<GatewayPaymentInfo> {
    let entity = payload
        .get("payload")
        .and_then(|p| p.get("payment"))
        .and_then(|p| p.get("entity"))?;

    let razorpay_payment_id = entity.get("id")?.as_str()?.to_owned();
    let razorpay_order_id = entity
        .get("order_id")
        .and_then(|v| v.as_str())
        .or_else(|| {
            payload
                .get("payload")
                .and_then(|p| p.get("order"))
                .and_then(|o| o.get("entity"))
                .and_then(|e| e.get("id"))
                .and_then(|v| v.as_str())
        })?
        .to_owned();

    let amount_paise = entity.get("amount")?.as_i64()?;
    let currency = entity
        .get("currency")
        .and_then(|v| v.as_str())
        .unwrap_or("INR")
        .to_owned();
    let status = entity
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let method = entity
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let error_description = entity
        .get("error_description")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    Some(GatewayPaymentInfo {
        razorpay_payment_id,
        razorpay_order_id,
        amount_paise,
        currency,
        status,
        method,
        error_description,
    })
}

pub async fn expire_unpaid_order_tx(pool: &sqlx::PgPool, order_id: Uuid) -> Result<bool, AppError> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let Some(order) = repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
    else {
        return Ok(false);
    };
    if order.status != "pending" {
        return Ok(false);
    }

    let reservations = repo::lock_stock_reservations_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    for resv in reservations {
        if resv.status == "active" {
            repo::release_reserved_variant_stock_tx(&mut tx, resv.variant_id, resv.quantity)
                .await
                .map_err(db_err)?;
        }
    }
    repo::mark_reservations_status_tx(&mut tx, order.id, "active", "expired")
        .await
        .map_err(db_err)?;
    let expired = repo::mark_order_expired_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(expired)
}

pub async fn reconcile_expired_pending_orders(state: &AppState) -> Result<usize, AppError> {
    let now = OffsetDateTime::now_utc();
    let overdue = repo::find_expired_pending_orders(&state.db, now)
        .await
        .map_err(db_err)?;
    let mut reconciled = 0usize;

    for row in overdue {
        if let Some(ref rzp_order_id) = row.razorpay_order_id {
            match state
                .payment_gateway
                .fetch_order_payments(rzp_order_id)
                .await
            {
                Ok(payments) => {
                    if let Some(captured) =
                        payments.iter().find(|p| p.status == "captured").cloned()
                    {
                        let _ =
                            process_captured_payment(state, captured, true, "reconciliation").await;
                        reconciled += 1;
                        continue;
                    }
                    if payments.iter().any(|p| p.status == "authorized") {
                        continue;
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        order_id = %row.id,
                        error = ?err,
                        "reconciliation skipped expiry because Razorpay lookup failed"
                    );
                    continue;
                }
            }
        }

        if expire_unpaid_order_tx(&state.db, row.id).await? {
            reconciled += 1;
        }
    }

    let pending_refunds = repo::find_pending_or_failed_refunds(&state.db)
        .await
        .map_err(db_err)?;
    for refund in pending_refunds {
        execute_or_reconcile_refund(state, &refund).await;
    }

    Ok(reconciled)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn formats_financial_year_invoice_numbers_within_16_chars() {
        assert_eq!(
            indian_financial_year_code(datetime!(2026 - 04 - 01 00:05:00 +05:30)),
            "2627"
        );
        assert_eq!(
            indian_financial_year_code(datetime!(2027 - 03 - 31 23:55:00 +05:30)),
            "2627"
        );
        assert_eq!(
            indian_financial_year_code(datetime!(2027 - 01 - 02 00:30:00 +05:30)),
            "2627"
        );

        let std_num = format_invoice_number("RBS", "2627", 1);
        assert_eq!(std_num, "RBS2627/00001");
        assert!(std_num.len() <= 16);

        let max_prefix = format_invoice_number("RABIST", "2627", 99_999);
        assert_eq!(max_prefix, "RABIST2627/99999");
        assert!(max_prefix.len() <= 16);
    }
}
