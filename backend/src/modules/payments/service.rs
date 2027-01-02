use std::collections::{BTreeMap, BTreeSet};

use apalis::prelude::TaskSink;
use ipnet::IpNet;
use serde_json::{Value as JsonValue, json};
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    jobs::{ProcessRazorpayWebhookJob, build_webhook_storage},
    middleware::RequestMeta,
    modules::{
        auth::{email::EmailMessage, repo as auth_repo},
        orders::{
            dto::{InvoiceLineItemSnapshotDto, OrderCreditNoteDto},
            repo::{self as orders_repo, OrderItemRow, OrderRow},
        },
        payments::{
            dto::{
                AdminWebhookEventDto, AdminWebhookEventsQuery, AdminWebhookEventsResponse,
                AdminWebhookRetryResponse, CreateAdminRefundPayload, OrderPaymentDto,
                OrderRefundDto, PaymentVerificationResponse, RefundLineItemDto,
                VerifyPaymentPayload,
            },
            gateway::{CreateGatewayRefundRequest, GatewayPaymentInfo},
            repo::{self, PaymentRow, RefundLineItemRow, RefundRow, WebhookEventRow},
        },
        returns::repo as returns_repo,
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
pub fn map_refund_line_item_dto(row: RefundLineItemRow) -> RefundLineItemDto {
    RefundLineItemDto {
        order_item_id: row.order_item_id,
        sku: row.sku,
        product_title: row.product_title,
        quantity: row.quantity,
        restock_qty: row.restock_qty,
        taxable_paise: row.taxable_paise,
        cgst_paise: row.cgst_paise,
        sgst_paise: row.sgst_paise,
        igst_paise: row.igst_paise,
        total_gst_paise: row.total_gst_paise,
        amount_paise: row.amount_paise,
    }
}

#[must_use]
pub fn map_refund_dto_with_items(row: RefundRow, items: Vec<RefundLineItemRow>) -> OrderRefundDto {
    OrderRefundDto {
        id: row.id,
        internal_refund_key: row.internal_refund_key,
        razorpay_refund_id: row.razorpay_refund_id,
        amount_paise: row.amount_paise,
        shipping_refund_paise: row.shipping_refund_paise,
        reason: row.reason,
        status: row.status,
        failure_reason: row.failure_reason,
        restock_items: row.restock_items,
        line_items: items.into_iter().map(map_refund_line_item_dto).collect(),
        processed_at: row.processed_at,
        created_at: row.created_at,
    }
}

#[must_use]
pub fn map_refund_dto(row: RefundRow) -> OrderRefundDto {
    map_refund_dto_with_items(row, Vec::new())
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

fn format_doc_number(prefix: &str, middle: &str, fy_code: &str, seq: i32) -> String {
    let clean_prefix = prefix.trim();
    let max_digits = 16usize.saturating_sub(clean_prefix.len() + middle.len() + fy_code.len() + 1);
    let pad = max_digits.clamp(1, 5);
    let formatted = format!("{clean_prefix}{middle}{fy_code}/{seq:0pad$}");
    if formatted.len() <= 16 {
        formatted
    } else {
        let compact = format!("{clean_prefix}{middle}{fy_code}/{seq}");
        compact.chars().take(16).collect()
    }
}

#[must_use]
pub fn format_invoice_number(prefix: &str, fy_code: &str, seq: i32) -> String {
    format_doc_number(prefix, "", fy_code, seq)
}

#[must_use]
pub fn format_credit_note_number(prefix: &str, fy_code: &str, seq: i32) -> String {
    format_doc_number(prefix, "C", fy_code, seq)
}

#[must_use]
pub fn map_credit_note_row(row: orders_repo::OrderCreditNoteRow) -> OrderCreditNoteDto {
    let line_items =
        serde_json::from_value::<Vec<InvoiceLineItemSnapshotDto>>(row.line_items_snapshot)
            .unwrap_or_default();
    OrderCreditNoteDto {
        id: row.id,
        refund_id: row.refund_id,
        invoice_id: row.invoice_id,
        credit_note_number: row.credit_note_number,
        fy_code: row.fy_code,
        reason: row.reason,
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

fn format_inr_for_email(paise: i64) -> String {
    let neg = if paise < 0 { "-" } else { "" };
    let abs = paise.unsigned_abs();
    let rupees = abs / 100;
    let rem = abs % 100;
    if rem == 0 {
        format!("{neg}Rs {rupees}")
    } else {
        format!("{neg}Rs {rupees}.{rem:02}")
    }
}

pub(crate) async fn send_order_email_best_effort(
    state: &AppState,
    to_email: &str,
    subject: &str,
    text_body: &str,
) {
    if let Err(err) = state
        .email
        .send(EmailMessage {
            to: to_email.to_owned(),
            subject: subject.to_owned(),
            text_body: text_body.to_owned(),
        })
        .await
    {
        tracing::warn!(
            error = ?err,
            subject,
            "best-effort order lifecycle email delivery failed"
        );
    }
}

pub(crate) async fn notify_order_email_for_user(
    state: &AppState,
    user_id: Uuid,
    subject: &str,
    text_body: &str,
) {
    if let Ok(Some(customer)) = orders_repo::find_order_customer(&state.db, user_id).await {
        send_order_email_best_effort(state, &customer.email, subject, text_body).await;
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

fn cum_ratio(total: i64, num: i64, den: i64) -> i64 {
    if den <= 0 || num <= 0 {
        return 0;
    }
    ((i128::from(total) * i128::from(num) + i128::from(den) / 2) / i128::from(den)) as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartialRefundSplit {
    pub taxable_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub amount_paise: i64,
}

#[must_use]
pub fn compute_partial_item_refund_amounts(
    item: &OrderItemRow,
    prev_refunded_qty: i32,
    req_qty: i32,
) -> PartialRefundSplit {
    let q = i64::from(item.quantity);
    let prev = i64::from(prev_refunded_qty);
    let cum = prev + i64::from(req_qty);

    let amount_paise = cum_ratio(item.line_inclusive_paise, cum, q)
        - cum_ratio(item.line_inclusive_paise, prev, q);
    let cgst_paise = cum_ratio(item.cgst_paise, cum, q) - cum_ratio(item.cgst_paise, prev, q);
    let sgst_paise = cum_ratio(item.sgst_paise, cum, q) - cum_ratio(item.sgst_paise, prev, q);
    let igst_paise = cum_ratio(item.igst_paise, cum, q) - cum_ratio(item.igst_paise, prev, q);
    let total_gst_paise = cgst_paise + sgst_paise + igst_paise;
    let taxable_paise = amount_paise - total_gst_paise;

    PartialRefundSplit {
        taxable_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        amount_paise,
    }
}

fn compute_shipping_refund_split(
    order: &OrderRow,
    shipping_refund_paise: i64,
) -> PartialRefundSplit {
    if shipping_refund_paise <= 0 || order.shipping_paise <= 0 {
        return PartialRefundSplit {
            taxable_paise: 0,
            cgst_paise: 0,
            sgst_paise: 0,
            igst_paise: 0,
            total_gst_paise: 0,
            amount_paise: 0,
        };
    }

    let total_gst_paise = cum_ratio(
        order.shipping_gst_paise,
        shipping_refund_paise,
        order.shipping_paise,
    );
    let taxable_paise = shipping_refund_paise - total_gst_paise;
    let (cgst_paise, sgst_paise, igst_paise) = if order.supply_type == "intra_state" {
        let half = total_gst_paise / 2;
        (half, total_gst_paise - half, 0)
    } else {
        (0, 0, total_gst_paise)
    };

    PartialRefundSplit {
        taxable_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        amount_paise: shipping_refund_paise,
    }
}

fn split_custom_adjustment_against_invoice(
    invoice: &orders_repo::OrderInvoiceRow,
    custom_paise: i64,
) -> PartialRefundSplit {
    if custom_paise <= 0 || invoice.grand_total_paise <= 0 {
        return PartialRefundSplit {
            taxable_paise: 0,
            cgst_paise: 0,
            sgst_paise: 0,
            igst_paise: 0,
            total_gst_paise: 0,
            amount_paise: 0,
        };
    }
    let cgst_paise = cum_ratio(invoice.cgst_paise, custom_paise, invoice.grand_total_paise);
    let sgst_paise = cum_ratio(invoice.sgst_paise, custom_paise, invoice.grand_total_paise);
    let igst_paise = cum_ratio(invoice.igst_paise, custom_paise, invoice.grand_total_paise);
    let total_gst_paise = cgst_paise + sgst_paise + igst_paise;
    let taxable_paise = custom_paise - total_gst_paise;

    PartialRefundSplit {
        taxable_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        amount_paise: custom_paise,
    }
}

async fn issue_credit_note_for_refund_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    order: &OrderRow,
    refund: &RefundRow,
    issued_at: OffsetDateTime,
) -> Result<Option<OrderCreditNoteDto>, AppError> {
    if refund.internal_refund_key.starts_with("dup_")
        || refund.internal_refund_key.starts_with("amt_")
    {
        return Ok(None);
    }

    if let Some(existing_id) = repo::find_credit_note_id_by_refund(&mut **tx, refund.id)
        .await
        .map_err(db_err)?
    {
        let notes = orders_repo::load_order_credit_notes(&mut **tx, order.id)
            .await
            .map_err(db_err)?;
        return Ok(notes
            .into_iter()
            .find(|n| n.id == existing_id)
            .map(map_credit_note_row));
    }

    let Some(invoice) = orders_repo::load_order_invoice(&mut **tx, order.id)
        .await
        .map_err(db_err)?
    else {
        return Ok(None);
    };

    let rli_rows = repo::load_refund_line_items_for_refund(&mut **tx, refund.id)
        .await
        .map_err(db_err)?;
    let order_items = orders_repo::load_order_items(&mut **tx, order.id)
        .await
        .map_err(db_err)?;
    let item_meta_by_id: BTreeMap<Uuid, &OrderItemRow> =
        order_items.iter().map(|i| (i.id, i)).collect();

    let mut total_taxable = 0_i64;
    let mut total_cgst = 0_i64;
    let mut total_sgst = 0_i64;
    let mut total_igst = 0_i64;
    let mut total_gst = 0_i64;
    let mut grand_total = 0_i64;
    let mut snapshot_lines: Vec<JsonValue> = Vec::new();

    for rli in &rli_rows {
        let meta = item_meta_by_id.get(&rli.order_item_id);
        let hsn_code = meta.map(|m| m.hsn_code.as_str()).unwrap_or("6204");
        let is_custom = meta.is_some_and(|m| m.is_custom_size);
        let unit_inclusive = if rli.quantity > 0 {
            rli.amount_paise / i64::from(rli.quantity)
        } else {
            rli.amount_paise
        };
        let gst_rate_bps = meta.map(|m| m.gst_rate_bps).unwrap_or(500);

        total_taxable += rli.taxable_paise;
        total_cgst += rli.cgst_paise;
        total_sgst += rli.sgst_paise;
        total_igst += rli.igst_paise;
        total_gst += rli.total_gst_paise;
        grand_total += rli.amount_paise;

        snapshot_lines.push(json!({
            "sku": rli.sku,
            "title": rli.product_title,
            "hsn_code": hsn_code,
            "quantity": rli.quantity,
            "is_custom_size": is_custom,
            "unit_inclusive_paise": unit_inclusive,
            "line_inclusive_paise": rli.amount_paise,
            "taxable_value_paise": rli.taxable_paise,
            "gst_rate_bps": gst_rate_bps,
            "cgst_paise": rli.cgst_paise,
            "sgst_paise": rli.sgst_paise,
            "igst_paise": rli.igst_paise,
            "total_gst_paise": rli.total_gst_paise
        }));
    }

    if refund.shipping_refund_paise > 0 {
        let s_split = compute_shipping_refund_split(order, refund.shipping_refund_paise);
        total_taxable += s_split.taxable_paise;
        total_cgst += s_split.cgst_paise;
        total_sgst += s_split.sgst_paise;
        total_igst += s_split.igst_paise;
        total_gst += s_split.total_gst_paise;
        grand_total += s_split.amount_paise;

        let shipping_bps = if s_split.taxable_paise > 0 && s_split.total_gst_paise > 0 {
            ((s_split.total_gst_paise * 10_000 + s_split.taxable_paise / 2) / s_split.taxable_paise)
                as i32
        } else {
            0
        };
        snapshot_lines.push(json!({
            "sku": "SHIPPING",
            "title": "Shipping & Handling Refund",
            "hsn_code": "9968",
            "quantity": 1,
            "is_custom_size": false,
            "unit_inclusive_paise": s_split.amount_paise,
            "line_inclusive_paise": s_split.amount_paise,
            "taxable_value_paise": s_split.taxable_paise,
            "gst_rate_bps": shipping_bps,
            "cgst_paise": s_split.cgst_paise,
            "sgst_paise": s_split.sgst_paise,
            "igst_paise": s_split.igst_paise,
            "total_gst_paise": s_split.total_gst_paise
        }));
    }

    let residual_paise = refund.amount_paise - grand_total;
    if residual_paise > 0 {
        let adj = split_custom_adjustment_against_invoice(&invoice, residual_paise);
        total_taxable += adj.taxable_paise;
        total_cgst += adj.cgst_paise;
        total_sgst += adj.sgst_paise;
        total_igst += adj.igst_paise;
        total_gst += adj.total_gst_paise;
        grand_total += adj.amount_paise;

        snapshot_lines.push(json!({
            "sku": "ADJUSTMENT",
            "title": format!("Refund Adjustment ({})", refund.reason),
            "hsn_code": "6204",
            "quantity": 1,
            "is_custom_size": false,
            "unit_inclusive_paise": adj.amount_paise,
            "line_inclusive_paise": adj.amount_paise,
            "taxable_value_paise": adj.taxable_paise,
            "gst_rate_bps": 0,
            "cgst_paise": adj.cgst_paise,
            "sgst_paise": adj.sgst_paise,
            "igst_paise": adj.igst_paise,
            "total_gst_paise": adj.total_gst_paise
        }));
    }

    if grand_total <= 0 {
        return Ok(None);
    }

    let prefix = tax_repo::load_settings(&mut **tx)
        .await
        .map_err(db_err)?
        .map(|s| s.invoice_prefix)
        .unwrap_or_else(|| "RBS".to_owned());
    let fy_code = indian_financial_year_code(issued_at);
    let seq = repo::allocate_credit_note_seq_tx(tx, &fy_code)
        .await
        .map_err(db_err)?;
    let cn_number = format_credit_note_number(&prefix, &fy_code, seq);
    let snapshot_json = JsonValue::Array(snapshot_lines);

    repo::insert_credit_note_tx(
        tx,
        order.id,
        invoice.id,
        refund.id,
        &fy_code,
        seq,
        &cn_number,
        &refund.reason,
        issued_at,
        &invoice.seller_legal_name,
        invoice.seller_gstin.as_deref(),
        &invoice.seller_address,
        &invoice.seller_state_name,
        &invoice.seller_state_code,
        &invoice.buyer_name,
        &invoice.delivery_address_text,
        &invoice.place_of_supply_code,
        &invoice.supply_type,
        total_taxable,
        total_cgst,
        total_sgst,
        total_igst,
        total_gst,
        grand_total,
        &snapshot_json,
    )
    .await
    .map_err(db_err)?;

    let notes = orders_repo::load_order_credit_notes(&mut **tx, order.id)
        .await
        .map_err(db_err)?;
    Ok(notes
        .into_iter()
        .find(|n| n.refund_id == refund.id)
        .map(map_credit_note_row))
}

async fn finalize_processed_refund(
    state: &AppState,
    refund_id: Uuid,
    razorpay_refund_id: &str,
) -> Option<OrderCreditNoteDto> {
    let mut tx = state.db.begin().await.ok()?;
    let refund = repo::lock_refund_by_id_tx(&mut tx, refund_id)
        .await
        .ok()??;

    let order = repo::lock_order_by_id_tx(&mut tx, refund.order_id)
        .await
        .ok()??;

    let was_already_processed = refund.status == "processed";
    repo::mark_refund_processed(&mut *tx, refund.id, razorpay_refund_id)
        .await
        .ok()?;

    let now = OffsetDateTime::now_utc();
    let credit_note = issue_credit_note_for_refund_tx(&mut tx, &order, &refund, now)
        .await
        .ok()
        .flatten();

    let _ = returns_repo::mark_return_completed_for_settled_refund(&mut *tx, refund.id).await;

    tx.commit().await.ok()?;

    if !was_already_processed {
        let cn_line = credit_note
            .as_ref()
            .map(|c| format!(" Credit Note: {}.", c.credit_note_number))
            .unwrap_or_default();
        notify_order_email_for_user(
            state,
            order.user_id,
            &format!("Rabistha Refund Processed for Order {}", order.order_number),
            &format!(
                "A refund of {} has been processed for order {} (Razorpay Ref: {}).{} Reason: {}",
                format_inr_for_email(refund.amount_paise),
                order.order_number,
                razorpay_refund_id,
                cn_line,
                refund.reason
            ),
        )
        .await;
    }

    credit_note
}

pub async fn execute_or_reconcile_refund(
    state: &AppState,
    refund: &RefundRow,
) -> Option<OrderCreditNoteDto> {
    let payment = repo::find_payment_by_id(&state.db, refund.payment_id)
        .await
        .ok()
        .flatten()?;
    let rzp_payment_id = payment.razorpay_payment_id.as_deref()?;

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
                return finalize_processed_refund(state, refund.id, &matched.razorpay_refund_id)
                    .await;
            }
        }
        Err(err) => {
            let _ = repo::mark_refund_failed(
                &state.db,
                refund.id,
                &format!("pre-check refunds lookup failed: {err:?}"),
            )
            .await;
            return None;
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
            finalize_processed_refund(state, refund.id, &created.razorpay_refund_id).await
        }
        Err(err) => {
            let _ = repo::mark_refund_failed(
                &state.db,
                refund.id,
                &format!("gateway refund error: {err:?}"),
            )
            .await;
            None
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

            notify_order_email_for_user(
                state,
                order.user_id,
                &format!("Rabistha Order Confirmed: {}", order.order_number),
                &format!(
                    "Thank you for shopping with Rabistha. Your payment of {} for order {} is confirmed. Tax Invoice: {}.",
                    format_inr_for_email(order.grand_total_paise),
                    order.order_number,
                    invoice_number
                ),
            )
            .await;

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

                notify_order_email_for_user(
                    state,
                    order.user_id,
                    &format!("Rabistha Order Confirmed: {}", order.order_number),
                    &format!(
                        "Your payment of {} for order {} has been received and your order is confirmed. Tax Invoice: {}.",
                        format_inr_for_email(order.grand_total_paise),
                        order.order_number,
                        invoice_number
                    ),
                )
                .await;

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
        let _ = execute_or_reconcile_refund(state, &refund).await;
    }

    Ok(reconciled)
}

async fn apply_ready_item_restock_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    restock_pairs: &[(Uuid, i32)],
) -> Result<(), AppError> {
    let variant_ids: Vec<Uuid> = restock_pairs
        .iter()
        .map(|(vid, _)| *vid)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    orders_repo::lock_variants_ascending_tx(tx, &variant_ids)
        .await
        .map_err(db_err)?;

    for (vid, qty) in restock_pairs {
        if *qty > 0 {
            orders_repo::increment_variant_stock_tx(tx, *vid, *qty)
                .await
                .map_err(db_err)?;
        }
    }
    Ok(())
}

pub async fn cancel_paid_order_and_refund(
    state: &AppState,
    admin_id: Uuid,
    order_id: Uuid,
    reason: &str,
    restock_items: bool,
    meta: RequestMeta,
) -> Result<Option<OrderCreditNoteDto>, AppError> {
    let clean_reason = reason.trim();
    if !(3..=300).contains(&clean_reason.len()) {
        let mut fields = ErrorFields::new();
        fields.insert(
            "reason".to_owned(),
            vec!["Cancellation reason must be between 3 and 300 characters.".to_owned()],
        );
        return Err(AppError::validation(
            "Invalid cancellation details.",
            fields,
        ));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let order = repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    if !matches!(order.status.as_str(), "paid" | "processing") {
        return Err(AppError::conflict(
            "Only paid or processing orders can be cancelled with refund.",
        ));
    }

    let order_items = orders_repo::load_order_items(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let item_totals = orders_repo::load_order_item_refund_totals(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let totals_map: BTreeMap<Uuid, (i32, i32)> = item_totals
        .into_iter()
        .map(|t| {
            (
                t.order_item_id,
                (t.refunded_qty as i32, t.restocked_qty as i32),
            )
        })
        .collect();

    let payment_opt = repo::find_captured_payment_for_order_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;

    let mut created_refund: Option<RefundRow> = None;
    let mut restock_pairs: Vec<(Uuid, i32)> = Vec::new();

    if let Some(payment) = payment_opt {
        let committed_paise = repo::sum_committed_refunds_for_payment_tx(&mut tx, payment.id)
            .await
            .map_err(db_err)?;
        let committed_shipping = repo::sum_committed_shipping_refunds_tx(&mut tx, order.id)
            .await
            .map_err(db_err)?;
        let max_refund_paise = (payment.amount_paise - committed_paise).max(0);

        if max_refund_paise > 0 {
            let mut item_lines: Vec<(&OrderItemRow, i32, i32, PartialRefundSplit)> = Vec::new();
            let mut items_total_paise = 0_i64;
            for item in &order_items {
                let (prev_refunded, prev_restocked) =
                    totals_map.get(&item.id).copied().unwrap_or((0, 0));
                let rem_qty = (item.quantity - prev_refunded).max(0);
                if rem_qty == 0 {
                    continue;
                }
                let split = compute_partial_item_refund_amounts(item, prev_refunded, rem_qty);
                let rem_restock_cap = (item.quantity - prev_restocked).max(0);
                let restock_qty =
                    if restock_items && !item.is_custom_size && item.variant_id.is_some() {
                        rem_qty.min(rem_restock_cap)
                    } else {
                        0
                    };
                if restock_qty > 0
                    && let Some(vid) = item.variant_id
                {
                    restock_pairs.push((vid, restock_qty));
                }
                items_total_paise += split.amount_paise;
                item_lines.push((item, rem_qty, restock_qty, split));
            }

            let rem_shipping = (order.shipping_paise - committed_shipping).max(0);
            let shipping_refund_paise =
                rem_shipping.min((max_refund_paise - items_total_paise).max(0));
            let refund_amount_paise =
                (items_total_paise + shipping_refund_paise).min(max_refund_paise);

            if refund_amount_paise > 0 {
                let key = format!("can_{}_{}", order.order_number, Uuid::new_v4().simple());
                let refund_row = repo::insert_refund_with_options_tx(
                    &mut tx,
                    &key[..key.len().min(60)],
                    order.id,
                    payment.id,
                    refund_amount_paise,
                    shipping_refund_paise,
                    clean_reason,
                    restock_items,
                    Some(admin_id),
                )
                .await
                .map_err(db_err)?;

                for (item, req_qty, restock_qty, split) in item_lines {
                    repo::insert_refund_line_item_tx(
                        &mut tx,
                        refund_row.id,
                        item.id,
                        req_qty,
                        restock_qty,
                        split.taxable_paise,
                        split.cgst_paise,
                        split.sgst_paise,
                        split.igst_paise,
                        split.total_gst_paise,
                        split.amount_paise,
                    )
                    .await
                    .map_err(db_err)?;
                }

                created_refund = Some(refund_row);
            }
        }
    }

    if !restock_pairs.is_empty() {
        apply_ready_item_restock_tx(&mut tx, &restock_pairs).await?;
    }

    orders_repo::mark_paid_order_cancelled_tx(&mut tx, order.id, clean_reason)
        .await
        .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "order.paid.cancelled",
        "orders",
        Some(&order.id.to_string()),
        json!({
            "order_number": order.order_number,
            "reason": clean_reason,
            "restock_items": restock_items,
            "refund_paise": created_refund.as_ref().map(|r| r.amount_paise).unwrap_or(0),
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    let credit_note = if let Some(ref refund) = created_refund {
        execute_or_reconcile_refund(state, refund).await
    } else {
        None
    };

    if created_refund.is_none() {
        notify_order_email_for_user(
            state,
            order.user_id,
            &format!("Rabistha Order Cancelled: {}", order.order_number),
            &format!(
                "Your order {} has been cancelled. Reason: {}",
                order.order_number, clean_reason
            ),
        )
        .await;
    }

    Ok(credit_note)
}

pub async fn create_admin_refund(
    state: &AppState,
    admin_id: Uuid,
    order_id: Uuid,
    payload: CreateAdminRefundPayload,
    meta: RequestMeta,
) -> Result<crate::modules::payments::dto::AdminRefundResponse, AppError> {
    create_admin_refund_with_key_prefix(
        state,
        admin_id,
        order_id,
        payload,
        "adm",
        "order.refund.initiated",
        meta,
    )
    .await
}

pub(crate) async fn create_admin_refund_with_key_prefix(
    state: &AppState,
    admin_id: Uuid,
    order_id: Uuid,
    payload: CreateAdminRefundPayload,
    key_prefix: &str,
    audit_action: &str,
    meta: RequestMeta,
) -> Result<crate::modules::payments::dto::AdminRefundResponse, AppError> {
    let clean_reason = payload.reason.trim();
    if !(3..=300).contains(&clean_reason.len()) {
        let mut fields = ErrorFields::new();
        fields.insert(
            "reason".to_owned(),
            vec!["Refund reason must be between 3 and 300 characters.".to_owned()],
        );
        return Err(AppError::validation("Invalid refund details.", fields));
    }
    if payload.shipping_refund_paise < 0 {
        return Err(AppError::bad_request(
            "Shipping refund amount cannot be negative.",
        ));
    }
    if payload.items.is_empty()
        && payload.shipping_refund_paise == 0
        && payload.custom_amount_paise.unwrap_or(0) <= 0
    {
        return Err(AppError::bad_request(
            "Select at least one garment item, shipping refund, or positive custom amount to refund.",
        ));
    }
    if !payload.items.is_empty() && payload.custom_amount_paise.is_some() {
        return Err(AppError::bad_request(
            "Provide either item quantities or a custom amount adjustment, not both.",
        ));
    }

    let mut seen_item_ids = BTreeSet::new();
    for item in &payload.items {
        if item.quantity <= 0 {
            return Err(AppError::bad_request("Refund quantity must be at least 1."));
        }
        if !seen_item_ids.insert(item.order_item_id) {
            return Err(AppError::bad_request(
                "Duplicate garment item in refund request.",
            ));
        }
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let order = repo::lock_order_by_id_tx(&mut tx, order_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;

    if !matches!(
        order.status.as_str(),
        "paid" | "processing" | "shipped" | "delivered" | "cancelled"
    ) {
        return Err(AppError::conflict(
            "Refunds require a paid, fulfilled, or cancelled captured order.",
        ));
    }

    let payment = repo::find_captured_payment_for_order_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| {
            AppError::conflict("No captured Razorpay payment exists on this order to refund.")
        })?;

    let committed_paise = repo::sum_committed_refunds_for_payment_tx(&mut tx, payment.id)
        .await
        .map_err(db_err)?;
    let remaining_refundable = (payment.amount_paise - committed_paise).max(0);
    if remaining_refundable <= 0 {
        return Err(AppError::conflict(
            "The captured payment on this order has already been fully refunded.",
        ));
    }

    let committed_shipping = repo::sum_committed_shipping_refunds_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    let remaining_shipping = (order.shipping_paise - committed_shipping).max(0);
    if payload.shipping_refund_paise > remaining_shipping {
        return Err(AppError::conflict(format!(
            "Shipping refund exceeds remaining refundable shipping balance ({remaining_shipping} paise)."
        )));
    }

    let order_items = orders_repo::load_order_items(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let items_by_id: BTreeMap<Uuid, &OrderItemRow> =
        order_items.iter().map(|i| (i.id, i)).collect();
    let item_totals = orders_repo::load_order_item_refund_totals(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let totals_map: BTreeMap<Uuid, (i32, i32)> = item_totals
        .into_iter()
        .map(|t| {
            (
                t.order_item_id,
                (t.refunded_qty as i32, t.restocked_qty as i32),
            )
        })
        .collect();

    let mut prepared_lines: Vec<(&OrderItemRow, i32, i32, PartialRefundSplit)> = Vec::new();
    let mut restock_pairs: Vec<(Uuid, i32)> = Vec::new();
    let mut computed_amount = payload.shipping_refund_paise;

    for req_item in &payload.items {
        let Some(order_item) = items_by_id.get(&req_item.order_item_id).copied() else {
            return Err(AppError::not_found(
                "One of the selected items does not belong to this order.",
            ));
        };
        let (prev_refunded, prev_restocked) =
            totals_map.get(&order_item.id).copied().unwrap_or((0, 0));
        if prev_refunded + req_item.quantity > order_item.quantity {
            return Err(AppError::conflict(format!(
                "Cannot refund {} unit(s) of {}; only {} unrefunded unit(s) remain.",
                req_item.quantity,
                order_item.product_title,
                (order_item.quantity - prev_refunded).max(0)
            )));
        }

        let want_restock = req_item.restock || payload.restock_items;
        let rem_restock_cap = (order_item.quantity - prev_restocked).max(0);
        let restock_qty =
            if want_restock && !order_item.is_custom_size && order_item.variant_id.is_some() {
                req_item.quantity.min(rem_restock_cap)
            } else {
                0
            };

        if restock_qty > 0
            && let Some(vid) = order_item.variant_id
        {
            restock_pairs.push((vid, restock_qty));
        }

        let split =
            compute_partial_item_refund_amounts(order_item, prev_refunded, req_item.quantity);
        computed_amount += split.amount_paise;
        prepared_lines.push((order_item, req_item.quantity, restock_qty, split));
    }

    if let Some(custom_paise) = payload.custom_amount_paise {
        if custom_paise <= 0 {
            return Err(AppError::bad_request(
                "Custom refund amount must be positive.",
            ));
        }
        computed_amount += custom_paise;
    }

    if computed_amount <= 0 {
        return Err(AppError::bad_request(
            "Computed refund total must be greater than zero.",
        ));
    }
    if computed_amount > remaining_refundable {
        return Err(AppError::conflict(format!(
            "Requested refund ({computed_amount} paise) exceeds remaining refundable captured amount ({remaining_refundable} paise)."
        )));
    }

    let any_restock = !restock_pairs.is_empty();
    if any_restock {
        apply_ready_item_restock_tx(&mut tx, &restock_pairs).await?;
    }

    let key = format!(
        "{key_prefix}_{}_{}",
        order.order_number,
        Uuid::new_v4().simple()
    );
    let refund_row = repo::insert_refund_with_options_tx(
        &mut tx,
        &key[..key.len().min(60)],
        order.id,
        payment.id,
        computed_amount,
        payload.shipping_refund_paise,
        clean_reason,
        any_restock || payload.restock_items,
        Some(admin_id),
    )
    .await
    .map_err(db_err)?;

    for (order_item, req_qty, restock_qty, split) in prepared_lines {
        repo::insert_refund_line_item_tx(
            &mut tx,
            refund_row.id,
            order_item.id,
            req_qty,
            restock_qty,
            split.taxable_paise,
            split.cgst_paise,
            split.sgst_paise,
            split.igst_paise,
            split.total_gst_paise,
            split.amount_paise,
        )
        .await
        .map_err(db_err)?;
    }

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        audit_action,
        "orders",
        Some(&order.id.to_string()),
        json!({
            "order_number": order.order_number,
            "refund_id": refund_row.id,
            "amount_paise": refund_row.amount_paise,
            "reason": clean_reason,
            "restock": any_restock,
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    let credit_note = execute_or_reconcile_refund(state, &refund_row).await;
    let fresh_refund = repo::find_refund_by_id(&state.db, refund_row.id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let fresh_lines = repo::load_refund_line_items_for_refund(&state.db, fresh_refund.id)
        .await
        .map_err(db_err)?;

    let message = if fresh_refund.status == "processed" {
        "Refund processed via Razorpay and recorded.".to_owned()
    } else {
        "Refund saved as failed or pending gateway confirmation; you can safely retry from Admin Orders.".to_owned()
    };

    Ok(crate::modules::payments::dto::AdminRefundResponse {
        refund: map_refund_dto_with_items(fresh_refund, fresh_lines),
        credit_note,
        message,
    })
}

pub async fn retry_admin_refund(
    state: &AppState,
    admin_id: Uuid,
    refund_id: Uuid,
    meta: RequestMeta,
) -> Result<crate::modules::payments::dto::AdminRefundResponse, AppError> {
    let refund = repo::find_refund_by_id(&state.db, refund_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Refund record not found."))?;

    if refund.status == "processed" {
        let lines = repo::load_refund_line_items_for_refund(&state.db, refund.id)
            .await
            .map_err(db_err)?;
        let notes = orders_repo::load_order_credit_notes(&state.db, refund.order_id)
            .await
            .map_err(db_err)?;
        let cn = notes
            .into_iter()
            .find(|n| n.refund_id == refund.id)
            .map(map_credit_note_row);
        return Ok(crate::modules::payments::dto::AdminRefundResponse {
            refund: map_refund_dto_with_items(refund, lines),
            credit_note: cn,
            message: "Refund is already processed.".to_owned(),
        });
    }

    let credit_note = execute_or_reconcile_refund(state, &refund).await;
    let fresh_refund = repo::find_refund_by_id(&state.db, refund.id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let lines = repo::load_refund_line_items_for_refund(&state.db, fresh_refund.id)
        .await
        .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &state.db,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "order.refund.retried",
        "refunds",
        Some(&fresh_refund.id.to_string()),
        json!({
            "order_id": fresh_refund.order_id,
            "status": fresh_refund.status,
            "razorpay_refund_id": fresh_refund.razorpay_refund_id,
        }),
    )
    .await
    .map_err(db_err)?;

    let message = if fresh_refund.status == "processed" {
        "Refund settled via Razorpay.".to_owned()
    } else {
        format!(
            "Refund retry did not settle: {}",
            fresh_refund.failure_reason
        )
    };

    Ok(crate::modules::payments::dto::AdminRefundResponse {
        refund: map_refund_dto_with_items(fresh_refund, lines),
        credit_note,
        message,
    })
}

fn map_webhook_event_dto(row: WebhookEventRow) -> AdminWebhookEventDto {
    AdminWebhookEventDto {
        id: row.id,
        provider: row.provider,
        event_id: row.event_id,
        event_type: row.event_type,
        status: row.status,
        error_message: row.error_message,
        attempts: row.attempts,
        received_at: row.received_at,
        last_attempt_at: row.last_attempt_at,
        processed_at: row.processed_at,
    }
}

pub async fn list_admin_webhook_events(
    state: &AppState,
    query: AdminWebhookEventsQuery,
) -> Result<AdminWebhookEventsResponse, AppError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(st) = status
        && !matches!(st, "queued" | "processed" | "ignored" | "failed")
    {
        return Err(AppError::bad_request("Unsupported webhook status filter."));
    }

    let rows = repo::list_admin_webhook_events(&state.db, status, limit)
        .await
        .map_err(db_err)?;

    Ok(AdminWebhookEventsResponse {
        items: rows.into_iter().map(map_webhook_event_dto).collect(),
    })
}

pub async fn retry_admin_webhook_event(
    state: &AppState,
    admin_id: Uuid,
    webhook_event_id: Uuid,
    meta: RequestMeta,
) -> Result<AdminWebhookRetryResponse, AppError> {
    let existing = repo::find_webhook_event(&state.db, webhook_event_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Webhook event not found."))?;

    if existing.status != "failed" {
        return Ok(AdminWebhookRetryResponse {
            event: map_webhook_event_dto(existing),
            message: "Webhook event is not in failed state.".to_owned(),
        });
    }

    let reset = repo::reset_webhook_event_for_retry(&state.db, webhook_event_id)
        .await
        .map_err(db_err)?;
    if reset {
        let mut storage = build_webhook_storage(&state.db);
        storage
            .push(ProcessRazorpayWebhookJob { webhook_event_id })
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to re-enqueue Razorpay webhook event");
                AppError::Internal
            })?;
    }

    auth_repo::insert_audit_log(
        &state.db,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "payment.webhook.retried",
        "webhook_events",
        Some(&webhook_event_id.to_string()),
        json!({ "event_id": existing.event_id, "event_type": existing.event_type }),
    )
    .await
    .map_err(db_err)?;

    let updated = repo::find_webhook_event(&state.db, webhook_event_id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    Ok(AdminWebhookRetryResponse {
        event: map_webhook_event_dto(updated),
        message: "Webhook event re-queued for background processing.".to_owned(),
    })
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

        let cn_std = format_credit_note_number("RBS", "2627", 1);
        assert_eq!(cn_std, "RBSC2627/00001");
        assert!(cn_std.len() <= 16);

        let cn_max = format_credit_note_number("RABIST", "2627", 12_345);
        assert!(cn_max.len() <= 16);
    }

    #[test]
    fn partial_refund_splits_partition_line_to_exact_paise() {
        let item = OrderItemRow {
            id: Uuid::new_v4(),
            product_id: None,
            variant_id: None,
            product_title: "Cotton Kurta".to_owned(),
            product_slug: "cotton-kurta".to_owned(),
            sku: "SKU-1".to_owned(),
            color_name: "Ivory".to_owned(),
            size_code: "M".to_owned(),
            hsn_code: "6204".to_owned(),
            generic_name: "Kurta".to_owned(),
            net_quantity: 1,
            material: "Cotton".to_owned(),
            quantity: 3,
            is_custom_size: false,
            custom_measurements: None,
            custom_note: String::new(),
            unit_inclusive_paise: 199_900,
            line_inclusive_paise: 599_701,
            taxable_value_paise: 571_144,
            gst_rate_bps: 500,
            cgst_paise: 14_278,
            sgst_paise: 14_279,
            igst_paise: 0,
            total_gst_paise: 28_557,
        };

        let first = compute_partial_item_refund_amounts(&item, 0, 1);
        let second = compute_partial_item_refund_amounts(&item, 1, 2);

        assert_eq!(
            first.taxable_paise + first.total_gst_paise,
            first.amount_paise
        );
        assert_eq!(
            second.taxable_paise + second.total_gst_paise,
            second.amount_paise
        );
        assert_eq!(
            first.amount_paise + second.amount_paise,
            item.line_inclusive_paise
        );
        assert_eq!(
            first.taxable_paise + second.taxable_paise,
            item.taxable_value_paise
        );
        assert_eq!(first.cgst_paise + second.cgst_paise, item.cgst_paise);
        assert_eq!(first.sgst_paise + second.sgst_paise, item.sgst_paise);
        assert_eq!(
            first.total_gst_paise + second.total_gst_paise,
            item.total_gst_paise
        );
    }
}
