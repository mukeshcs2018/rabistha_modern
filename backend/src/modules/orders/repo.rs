use serde_json::Value as JsonValue;
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct CheckoutCartItemRow {
    pub cart_item_id: Uuid,
    pub variant_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
    pub sku: String,
    pub color_name: String,
    pub size_code: String,
    pub price_paise: i64,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub variant_is_active: bool,
    pub product_slug: String,
    pub product_title: String,
    pub product_status: String,
    pub allow_custom_size: bool,
    pub category_is_active: bool,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub care_instructions: String,
    pub country_of_origin: String,
    pub manufacturer_details: String,
    pub consumer_care_contact: String,
    pub manufacture_month_year: String,
    pub product_hsn_code: String,
    pub custom_base_price_paise: i64,
}

#[derive(Debug, Clone)]
pub struct OrderRow {
    pub id: Uuid,
    pub order_number: String,
    pub user_id: Uuid,
    pub idempotency_key: String,
    pub status: String,
    pub currency: String,
    pub shipping_recipient_name: String,
    pub shipping_phone: String,
    pub shipping_line1: String,
    pub shipping_line2: Option<String>,
    pub shipping_landmark: Option<String>,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_state_code: String,
    pub shipping_pincode: String,
    pub seller_legal_name: String,
    pub seller_gstin: Option<String>,
    pub seller_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub place_of_supply_code: String,
    pub supply_type: String,
    pub shipping_zone_code: String,
    pub shipping_zone_name: String,
    pub origin_pincode: String,
    pub billable_weight_grams: i64,
    pub delivery_days_min: i32,
    pub delivery_days_max: i32,
    pub has_custom_items: bool,
    pub custom_tailoring_days_min: Option<i32>,
    pub custom_tailoring_days_max: Option<i32>,
    pub subtotal_paise: i64,
    pub discount_paise: i64,
    pub shipping_paise: i64,
    pub shipping_taxable_paise: i64,
    pub shipping_gst_paise: i64,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub tracking_carrier: String,
    pub tracking_number: String,
    pub tracking_url: String,
    pub cancel_reason: String,
    pub expires_at: OffsetDateTime,
    pub paid_at: Option<OffsetDateTime>,
    pub shipped_at: Option<OffsetDateTime>,
    pub delivered_at: Option<OffsetDateTime>,
    pub expired_at: Option<OffsetDateTime>,
    pub cancelled_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct OrderSummaryRow {
    pub id: Uuid,
    pub order_number: String,
    pub status: String,
    pub currency: String,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_pincode: String,
    pub subtotal_paise: i64,
    pub shipping_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub item_count: i64,
    pub invoice_number: Option<String>,
    pub expires_at: OffsetDateTime,
    pub paid_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct OrderItemRow {
    pub id: Uuid,
    pub product_id: Option<Uuid>,
    pub variant_id: Option<Uuid>,
    pub product_title: String,
    pub product_slug: String,
    pub sku: String,
    pub color_name: String,
    pub size_code: String,
    pub hsn_code: String,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
    pub unit_inclusive_paise: i64,
    pub line_inclusive_paise: i64,
    pub taxable_value_paise: i64,
    pub gst_rate_bps: i32,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
}

#[derive(Debug, Clone)]
pub struct OrderInvoiceRow {
    pub id: Uuid,
    pub invoice_number: String,
    pub fy_code: String,
    pub issued_at: OffsetDateTime,
    pub seller_legal_name: String,
    pub seller_gstin: Option<String>,
    pub seller_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub buyer_name: String,
    pub delivery_address_text: String,
    pub place_of_supply_code: String,
    pub supply_type: String,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub line_items_snapshot: JsonValue,
}

#[derive(Debug, Clone)]
pub struct OrderCreditNoteRow {
    pub id: Uuid,
    pub refund_id: Uuid,
    pub invoice_id: Uuid,
    pub credit_note_number: String,
    pub fy_code: String,
    pub reason: String,
    pub issued_at: OffsetDateTime,
    pub seller_legal_name: String,
    pub seller_gstin: Option<String>,
    pub seller_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub buyer_name: String,
    pub delivery_address_text: String,
    pub place_of_supply_code: String,
    pub supply_type: String,
    pub taxable_total_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub line_items_snapshot: JsonValue,
}

#[derive(Debug, Clone)]
pub struct OrderItemRefundTotalsRow {
    pub order_item_id: Uuid,
    pub refunded_qty: i64,
    pub restocked_qty: i64,
}

#[derive(Debug, Clone)]
pub struct AdminOrderCustomerRow {
    pub id: Uuid,
    pub full_name: String,
    pub email: String,
    pub is_blocked: bool,
}

#[derive(Debug, Clone)]
pub struct AdminOrderSummaryRow {
    pub id: Uuid,
    pub order_number: String,
    pub status: String,
    pub currency: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_email: String,
    pub shipping_city: String,
    pub shipping_state: String,
    pub shipping_pincode: String,
    pub subtotal_paise: i64,
    pub shipping_paise: i64,
    pub total_gst_paise: i64,
    pub grand_total_paise: i64,
    pub total_refunded_paise: i64,
    pub item_count: i64,
    pub has_custom_items: bool,
    pub has_failed_refund: bool,
    pub tracking_carrier: String,
    pub tracking_number: String,
    pub invoice_number: Option<String>,
    pub paid_at: Option<OffsetDateTime>,
    pub shipped_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

pub async fn find_order_by_idempotency<'e, E>(
    exec: E,
    user_id: Uuid,
    idempotency_key: &str,
) -> Result<Option<OrderRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderRow,
        r#"
        SELECT
            id, order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            tracking_carrier, tracking_number, tracking_url, cancel_reason,
            expires_at, paid_at, shipped_at, delivered_at, expired_at, cancelled_at, created_at
        FROM orders
        WHERE user_id = $1 AND idempotency_key = $2
        "#,
        user_id,
        idempotency_key
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_order_for_user<'e, E>(
    exec: E,
    order_id: Uuid,
    user_id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderRow,
        r#"
        SELECT
            id, order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            tracking_carrier, tracking_number, tracking_url, cancel_reason,
            expires_at, paid_at, shipped_at, delivered_at, expired_at, cancelled_at, created_at
        FROM orders
        WHERE id = $1 AND user_id = $2
        "#,
        order_id,
        user_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn lock_order_for_user(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    user_id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderRow,
        r#"
        SELECT
            id, order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            tracking_carrier, tracking_number, tracking_url, cancel_reason,
            expires_at, paid_at, shipped_at, delivered_at, expired_at, cancelled_at, created_at
        FROM orders
        WHERE id = $1 AND user_id = $2
        FOR UPDATE
        "#,
        order_id,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn find_latest_pending_order_for_user(
    pool: &PgPool,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<OrderSummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderSummaryRow,
        r#"
        SELECT
            o.id, o.order_number, o.status, o.currency,
            o.shipping_city, o.shipping_state, o.shipping_pincode,
            o.subtotal_paise, o.shipping_paise, o.total_gst_paise, o.grand_total_paise,
            COALESCE((SELECT SUM(oi.quantity)::BIGINT FROM order_items oi WHERE oi.order_id = o.id), 0) AS "item_count!",
            inv.invoice_number AS "invoice_number?",
            o.expires_at, o.paid_at, o.created_at
        FROM orders o
        LEFT JOIN invoices inv ON inv.order_id = o.id
        WHERE o.user_id = $1
          AND o.status = 'pending'
          AND o.expires_at > $2
        ORDER BY o.created_at DESC
        LIMIT 1
        "#,
        user_id,
        now
    )
    .fetch_optional(pool)
    .await
}

pub async fn list_orders_for_user(
    pool: &PgPool,
    user_id: Uuid,
    cursor_ts: Option<OffsetDateTime>,
    cursor_id: Option<Uuid>,
    limit_plus_one: i64,
) -> Result<Vec<OrderSummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderSummaryRow,
        r#"
        SELECT
            o.id, o.order_number, o.status, o.currency,
            o.shipping_city, o.shipping_state, o.shipping_pincode,
            o.subtotal_paise, o.shipping_paise, o.total_gst_paise, o.grand_total_paise,
            COALESCE((SELECT SUM(oi.quantity)::BIGINT FROM order_items oi WHERE oi.order_id = o.id), 0) AS "item_count!",
            inv.invoice_number AS "invoice_number?",
            o.expires_at, o.paid_at, o.created_at
        FROM orders o
        LEFT JOIN invoices inv ON inv.order_id = o.id
        WHERE o.user_id = $1
          AND (
              $2::TIMESTAMPTZ IS NULL
              OR (o.created_at, o.id) < ($2, $3)
          )
        ORDER BY o.created_at DESC, o.id DESC
        LIMIT $4
        "#,
        user_id,
        cursor_ts,
        cursor_id,
        limit_plus_one
    )
    .fetch_all(pool)
    .await
}

pub async fn load_order_items<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<OrderItemRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderItemRow,
        r#"
        SELECT
            id, product_id, variant_id, product_title, product_slug, sku,
            color_name, size_code, hsn_code, generic_name, net_quantity, material,
            quantity, is_custom_size, custom_measurements, custom_note,
            unit_inclusive_paise, line_inclusive_paise, taxable_value_paise,
            gst_rate_bps, cgst_paise, sgst_paise, igst_paise, total_gst_paise
        FROM order_items
        WHERE order_id = $1
        ORDER BY created_at ASC, id ASC
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn load_order_invoice<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Option<OrderInvoiceRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderInvoiceRow,
        r#"
        SELECT
            id, invoice_number, fy_code, issued_at,
            seller_legal_name, seller_gstin, seller_address,
            seller_state_name, seller_state_code,
            buyer_name, delivery_address_text, place_of_supply_code, supply_type,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise,
            total_gst_paise, grand_total_paise, line_items_snapshot
        FROM invoices
        WHERE order_id = $1
        "#,
        order_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn load_order_credit_notes<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<OrderCreditNoteRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderCreditNoteRow,
        r#"
        SELECT
            id, refund_id, invoice_id, credit_note_number, fy_code, reason, issued_at,
            seller_legal_name, seller_gstin, seller_address,
            seller_state_name, seller_state_code,
            buyer_name, delivery_address_text, place_of_supply_code, supply_type,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise,
            total_gst_paise, grand_total_paise, line_items_snapshot
        FROM credit_notes
        WHERE order_id = $1
        ORDER BY issued_at ASC, id ASC
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn load_order_item_refund_totals<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<OrderItemRefundTotalsRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderItemRefundTotalsRow,
        r#"
        SELECT
            rli.order_item_id,
            COALESCE(SUM(rli.quantity)::BIGINT, 0) AS "refunded_qty!",
            COALESCE(SUM(rli.restock_qty)::BIGINT, 0) AS "restocked_qty!"
        FROM refund_line_items rli
        JOIN refunds r ON r.id = rli.refund_id
        WHERE r.order_id = $1
          AND r.status IN ('pending', 'processed', 'failed')
        GROUP BY rli.order_item_id
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn find_order_by_id<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        OrderRow,
        r#"
        SELECT
            id, order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            tracking_carrier, tracking_number, tracking_url, cancel_reason,
            expires_at, paid_at, shipped_at, delivered_at, expired_at, cancelled_at, created_at
        FROM orders
        WHERE id = $1
        "#,
        order_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_order_customer<'e, E>(
    exec: E,
    user_id: Uuid,
) -> Result<Option<AdminOrderCustomerRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        AdminOrderCustomerRow,
        r#"
        SELECT id, full_name, email, (blocked_at IS NOT NULL) AS "is_blocked!"
        FROM users
        WHERE id = $1
        "#,
        user_id
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn list_admin_orders(
    pool: &PgPool,
    status: Option<&str>,
    search: Option<&str>,
    has_custom_items: Option<bool>,
    attention_only: bool,
    cursor_ts: Option<OffsetDateTime>,
    cursor_id: Option<Uuid>,
    limit_plus_one: i64,
) -> Result<Vec<AdminOrderSummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminOrderSummaryRow,
        r#"
        SELECT
            o.id, o.order_number, o.status, o.currency,
            u.id AS customer_id,
            u.full_name AS customer_name,
            u.email AS customer_email,
            o.shipping_city, o.shipping_state, o.shipping_pincode,
            o.subtotal_paise, o.shipping_paise, o.total_gst_paise, o.grand_total_paise,
            COALESCE((
                SELECT SUM(r.amount_paise)::BIGINT
                FROM refunds r
                WHERE r.order_id = o.id AND r.status = 'processed'
            ), 0) AS "total_refunded_paise!",
            COALESCE((
                SELECT SUM(oi.quantity)::BIGINT
                FROM order_items oi
                WHERE oi.order_id = o.id
            ), 0) AS "item_count!",
            o.has_custom_items,
            EXISTS(
                SELECT 1
                FROM refunds r
                WHERE r.order_id = o.id AND r.status = 'failed'
            ) AS "has_failed_refund!",
            o.tracking_carrier,
            o.tracking_number,
            inv.invoice_number AS "invoice_number?",
            o.paid_at, o.shipped_at, o.created_at
        FROM orders o
        JOIN users u ON u.id = o.user_id
        LEFT JOIN invoices inv ON inv.order_id = o.id
        WHERE ($1::TEXT IS NULL OR o.status = $1)
          AND ($2::BOOLEAN IS NULL OR o.has_custom_items = $2)
          AND (
              $3::BOOLEAN = FALSE
              OR EXISTS(SELECT 1 FROM refunds rf WHERE rf.order_id = o.id AND rf.status = 'failed')
              OR (o.status = 'pending' AND o.expires_at <= now())
          )
          AND (
              $4::TEXT IS NULL
              OR o.order_number ILIKE '%' || $4 || '%'
              OR u.email ILIKE '%' || $4 || '%'
              OR o.shipping_phone ILIKE '%' || $4 || '%'
              OR o.shipping_recipient_name ILIKE '%' || $4 || '%'
              OR EXISTS(
                  SELECT 1
                  FROM payments p
                  WHERE p.order_id = o.id
                    AND (
                        p.razorpay_order_id ILIKE '%' || $4 || '%'
                        OR COALESCE(p.razorpay_payment_id, '') ILIKE '%' || $4 || '%'
                    )
              )
          )
          AND (
              $5::TIMESTAMPTZ IS NULL
              OR (o.created_at, o.id) < ($5, $6)
          )
        ORDER BY o.created_at DESC, o.id DESC
        LIMIT $7
        "#,
        status,
        has_custom_items,
        attention_only,
        search,
        cursor_ts,
        cursor_id,
        limit_plus_one
    )
    .fetch_all(pool)
    .await
}

pub async fn count_failed_refunds(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT COUNT(*)::BIGINT AS "c!" FROM refunds WHERE status = 'failed'"#)
        .fetch_one(pool)
        .await
}

pub async fn count_failed_webhooks(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*)::BIGINT AS "c!" FROM webhook_events WHERE status = 'failed'"#
    )
    .fetch_one(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_order_fulfilment_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    target_status: &str,
    tracking_carrier: Option<&str>,
    tracking_number: Option<&str>,
    tracking_url: Option<&str>,
    shipped_at: Option<OffsetDateTime>,
    delivered_at: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE orders
        SET status = $2,
            tracking_carrier = COALESCE($3, tracking_carrier),
            tracking_number = COALESCE($4, tracking_number),
            tracking_url = COALESCE($5, tracking_url),
            shipped_at = COALESCE($6, shipped_at),
            delivered_at = COALESCE($7, delivered_at),
            updated_at = now()
        WHERE id = $1
        "#,
        order_id,
        target_status,
        tracking_carrier,
        tracking_number,
        tracking_url,
        shipped_at,
        delivered_at
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn mark_paid_order_cancelled_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    reason: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE orders
        SET status = 'cancelled',
            cancel_reason = $2,
            cancelled_at = now(),
            updated_at = now()
        WHERE id = $1 AND status IN ('paid', 'processing')
        "#,
        order_id,
        reason
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn lock_variants_ascending_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    if variant_ids.is_empty() {
        return Ok(());
    }
    sqlx::query_scalar!(
        r#"
        SELECT id
        FROM product_variants
        WHERE id = ANY($1)
        ORDER BY id ASC
        FOR UPDATE
        "#,
        variant_ids
    )
    .fetch_all(&mut **tx)
    .await?;
    Ok(())
}

pub async fn increment_variant_stock_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    quantity: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE product_variants
        SET stock_qty = stock_qty + $2,
            updated_at = now()
        WHERE id = $1
        "#,
        variant_id,
        quantity
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn lock_cart_for_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT id
        FROM carts
        WHERE user_id = $1 AND expires_at > $2
        FOR UPDATE
        "#,
        user_id,
        now
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_cart_items_and_variants_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
) -> Result<Vec<CheckoutCartItemRow>, sqlx::Error> {
    // Lock variant rows in deterministic UUID order to avoid AB-BA deadlocks across concurrent checkouts.
    sqlx::query_as!(
        CheckoutCartItemRow,
        r#"
        SELECT
            ci.id AS cart_item_id,
            pv.id AS variant_id,
            p.id AS product_id,
            ci.quantity,
            ci.is_custom_size,
            ci.custom_measurements,
            ci.custom_note,
            pv.sku,
            pv.color_name,
            pv.size_code,
            pv.price_paise,
            pv.stock_qty,
            pv.reserved_qty,
            pv.weight_grams,
            pv.length_cm,
            pv.width_cm,
            pv.height_cm,
            pv.is_active AS variant_is_active,
            p.slug AS product_slug,
            p.title AS product_title,
            p.status AS product_status,
            p.allow_custom_size,
            c.is_active AS category_is_active,
            p.generic_name,
            p.net_quantity,
            p.material,
            p.care_instructions,
            p.country_of_origin,
            p.manufacturer_details,
            p.consumer_care_contact,
            p.manufacture_month_year,
            p.hsn_code AS product_hsn_code,
            COALESCE(
                (
                    SELECT MIN(v2.price_paise)
                    FROM product_variants v2
                    WHERE v2.product_id = pv.product_id
                      AND LOWER(v2.color_name) = LOWER(pv.color_name)
                      AND v2.is_active = TRUE
                      AND v2.size_code IN ('XS', 'S', 'M', 'L', 'XL', 'FREE')
                ),
                pv.price_paise
            ) AS "custom_base_price_paise!"
        FROM cart_items ci
        JOIN product_variants pv ON pv.id = ci.variant_id
        JOIN products p ON p.id = pv.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE ci.cart_id = $1
        ORDER BY pv.id ASC, ci.id ASC
        FOR UPDATE OF pv
        "#,
        cart_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn reserve_variant_stock_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    quantity: i32,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE product_variants
        SET reserved_qty = reserved_qty + $2,
            updated_at = now()
        WHERE id = $1
          AND is_active = TRUE
          AND (stock_qty - reserved_qty) >= $2
        "#,
        variant_id,
        quantity
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_order_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_number: &str,
    user_id: Uuid,
    idempotency_key: &str,
    shipping_recipient_name: &str,
    shipping_phone: &str,
    shipping_line1: &str,
    shipping_line2: Option<&str>,
    shipping_landmark: Option<&str>,
    shipping_city: &str,
    shipping_state: &str,
    shipping_state_code: &str,
    shipping_pincode: &str,
    seller_legal_name: &str,
    seller_gstin: Option<&str>,
    seller_address: &str,
    seller_state_name: &str,
    seller_state_code: &str,
    place_of_supply_code: &str,
    supply_type: &str,
    shipping_zone_code: &str,
    shipping_zone_name: &str,
    origin_pincode: &str,
    billable_weight_grams: i64,
    delivery_days_min: i32,
    delivery_days_max: i32,
    has_custom_items: bool,
    custom_tailoring_days_min: Option<i32>,
    custom_tailoring_days_max: Option<i32>,
    subtotal_paise: i64,
    shipping_paise: i64,
    shipping_taxable_paise: i64,
    shipping_gst_paise: i64,
    taxable_total_paise: i64,
    cgst_paise: i64,
    sgst_paise: i64,
    igst_paise: i64,
    total_gst_paise: i64,
    grand_total_paise: i64,
    expires_at: OffsetDateTime,
) -> Result<OrderRow, sqlx::Error> {
    sqlx::query_as!(
        OrderRow,
        r#"
        INSERT INTO orders (
            order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            expires_at
        )
        VALUES (
            $1, $2, $3, 'pending', 'INR',
            $4, $5, $6, $7,
            $8, $9, $10, $11, $12,
            $13, $14, $15, $16,
            $17, $18, $19,
            $20, $21, $22,
            $23, $24, $25,
            $26, $27, $28,
            $29, 0, $30, $31, $32,
            $33, $34, $35, $36, $37, $38,
            $39
        )
        RETURNING
            id, order_number, user_id, idempotency_key, status, currency,
            shipping_recipient_name, shipping_phone, shipping_line1, shipping_line2,
            shipping_landmark, shipping_city, shipping_state, shipping_state_code, shipping_pincode,
            seller_legal_name, seller_gstin, seller_address, seller_state_name,
            seller_state_code, place_of_supply_code, supply_type,
            shipping_zone_code, shipping_zone_name, origin_pincode,
            billable_weight_grams, delivery_days_min, delivery_days_max,
            has_custom_items, custom_tailoring_days_min, custom_tailoring_days_max,
            subtotal_paise, discount_paise, shipping_paise, shipping_taxable_paise, shipping_gst_paise,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise, total_gst_paise, grand_total_paise,
            tracking_carrier, tracking_number, tracking_url, cancel_reason,
            expires_at, paid_at, shipped_at, delivered_at, expired_at, cancelled_at, created_at
        "#,
        order_number,
        user_id,
        idempotency_key,
        shipping_recipient_name,
        shipping_phone,
        shipping_line1,
        shipping_line2,
        shipping_landmark,
        shipping_city,
        shipping_state,
        shipping_state_code,
        shipping_pincode,
        seller_legal_name,
        seller_gstin,
        seller_address,
        seller_state_name,
        seller_state_code,
        place_of_supply_code,
        supply_type,
        shipping_zone_code,
        shipping_zone_name,
        origin_pincode,
        billable_weight_grams,
        delivery_days_min,
        delivery_days_max,
        has_custom_items,
        custom_tailoring_days_min,
        custom_tailoring_days_max,
        subtotal_paise,
        shipping_paise,
        shipping_taxable_paise,
        shipping_gst_paise,
        taxable_total_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        grand_total_paise,
        expires_at
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_order_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    product_id: Uuid,
    variant_id: Uuid,
    product_title: &str,
    product_slug: &str,
    sku: &str,
    color_name: &str,
    size_code: &str,
    hsn_code: &str,
    generic_name: &str,
    net_quantity: i16,
    material: &str,
    care_instructions: &str,
    country_of_origin: &str,
    manufacturer_details: &str,
    consumer_care_contact: &str,
    manufacture_month_year: &str,
    quantity: i32,
    is_custom_size: bool,
    custom_measurements: Option<&JsonValue>,
    custom_note: &str,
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
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO order_items (
            order_id, product_id, variant_id, product_title, product_slug, sku,
            color_name, size_code, hsn_code, generic_name, net_quantity, material,
            care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, quantity,
            is_custom_size, custom_measurements, custom_note,
            unit_inclusive_paise, line_inclusive_paise, taxable_value_paise,
            gst_rate_bps, cgst_paise, sgst_paise, igst_paise, total_gst_paise,
            surcharge_separate_taxable_paise, surcharge_separate_gst_paise
        )
        VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10, $11, $12,
            $13, $14, $15,
            $16, $17, $18,
            $19, $20, $21,
            $22, $23, $24,
            $25, $26, $27, $28, $29,
            $30, $31
        )
        "#,
        order_id,
        product_id,
        variant_id,
        product_title,
        product_slug,
        sku,
        color_name,
        size_code,
        hsn_code,
        generic_name,
        net_quantity,
        material,
        care_instructions,
        country_of_origin,
        manufacturer_details,
        consumer_care_contact,
        manufacture_month_year,
        quantity,
        is_custom_size,
        custom_measurements,
        custom_note,
        unit_inclusive_paise,
        line_inclusive_paise,
        taxable_value_paise,
        gst_rate_bps,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        surcharge_separate_taxable_paise,
        surcharge_separate_gst_paise
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn insert_stock_reservation_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    variant_id: Uuid,
    quantity: i32,
    expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO stock_reservations (order_id, variant_id, quantity, status, expires_at)
        VALUES ($1, $2, $3, 'active', $4)
        ON CONFLICT (order_id, variant_id) DO UPDATE
            SET quantity = stock_reservations.quantity + EXCLUDED.quantity
        "#,
        order_id,
        variant_id,
        quantity,
        expires_at
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
