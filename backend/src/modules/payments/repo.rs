use serde_json::Value as JsonValue;
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PaymentRow {
    pub id: Uuid,
    pub order_id: Uuid,
    pub razorpay_order_id: String,
    pub razorpay_payment_id: Option<String>,
    pub amount_paise: i64,
    pub currency: String,
    pub status: String,
    pub method: String,
    pub signature_verified: bool,
    pub failure_reason: String,
    pub captured_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct RefundRow {
    pub id: Uuid,
    pub internal_refund_key: String,
    pub order_id: Uuid,
    pub payment_id: Uuid,
    pub razorpay_refund_id: Option<String>,
    pub amount_paise: i64,
    pub reason: String,
    pub status: String,
    pub failure_reason: String,
    pub processed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct StockReservationRow {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i32,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct VariantAvailabilityRow {
    pub id: Uuid,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub is_active: bool,
    pub product_status: String,
}

#[derive(Debug, Clone)]
pub struct WebhookEventRow {
    pub id: Uuid,
    pub event_id: String,
    pub event_type: String,
    pub payload: JsonValue,
    pub signature_valid: bool,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct ExpiredPendingOrderRow {
    pub id: Uuid,
    pub order_number: String,
    pub razorpay_order_id: Option<String>,
}

pub async fn load_order_payments<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<PaymentRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        PaymentRow,
        r#"
        SELECT
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        FROM payments
        WHERE order_id = $1
        ORDER BY created_at DESC, id DESC
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn load_order_refunds<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<RefundRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        RefundRow,
        r#"
        SELECT
            id, internal_refund_key, order_id, payment_id, razorpay_refund_id,
            amount_paise, reason, status, failure_reason, processed_at, created_at
        FROM refunds
        WHERE order_id = $1
        ORDER BY created_at DESC, id DESC
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn find_latest_razorpay_order_id<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Option<String>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        SELECT razorpay_order_id
        FROM payments
        WHERE order_id = $1
        ORDER BY created_at DESC
        LIMIT 1
        "#,
        order_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_order_id_by_rzp_order_id<'e, E>(
    exec: E,
    razorpay_order_id: &str,
) -> Result<Option<Uuid>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        SELECT order_id
        FROM payments
        WHERE razorpay_order_id = $1
        LIMIT 1
        "#,
        razorpay_order_id
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_payment_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    razorpay_order_id: &str,
    razorpay_payment_id: Option<&str>,
    amount_paise: i64,
    status: &str,
    method: &str,
    signature_verified: bool,
    failure_reason: &str,
    captured_at: Option<OffsetDateTime>,
) -> Result<PaymentRow, sqlx::Error> {
    sqlx::query_as!(
        PaymentRow,
        r#"
        INSERT INTO payments (
            order_id, razorpay_order_id, razorpay_payment_id, amount_paise,
            currency, status, method, signature_verified, failure_reason, captured_at
        )
        VALUES ($1, $2, $3, $4, 'INR', $5, $6, $7, $8, $9)
        RETURNING
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        "#,
        order_id,
        razorpay_order_id,
        razorpay_payment_id,
        amount_paise,
        status,
        method,
        signature_verified,
        failure_reason,
        captured_at
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn lock_payment_by_rzp_payment_id_tx(
    tx: &mut Transaction<'_, Postgres>,
    razorpay_payment_id: &str,
) -> Result<Option<PaymentRow>, sqlx::Error> {
    sqlx::query_as!(
        PaymentRow,
        r#"
        SELECT
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        FROM payments
        WHERE razorpay_payment_id = $1
        FOR UPDATE
        "#,
        razorpay_payment_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_pending_payment_slot_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    razorpay_order_id: &str,
) -> Result<Option<PaymentRow>, sqlx::Error> {
    sqlx::query_as!(
        PaymentRow,
        r#"
        SELECT
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        FROM payments
        WHERE order_id = $1
          AND razorpay_order_id = $2
          AND razorpay_payment_id IS NULL
        FOR UPDATE
        "#,
        order_id,
        razorpay_order_id
    )
    .fetch_optional(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_payment_by_id_tx(
    tx: &mut Transaction<'_, Postgres>,
    payment_id: Uuid,
    razorpay_payment_id: Option<&str>,
    status: &str,
    method: &str,
    signature_verified: bool,
    failure_reason: &str,
    captured_at: Option<OffsetDateTime>,
) -> Result<PaymentRow, sqlx::Error> {
    sqlx::query_as!(
        PaymentRow,
        r#"
        UPDATE payments
        SET razorpay_payment_id = COALESCE($2, razorpay_payment_id),
            status = $3,
            method = CASE WHEN $4 <> '' THEN $4 ELSE method END,
            signature_verified = signature_verified OR $5,
            failure_reason = CASE WHEN $6 <> '' THEN $6 ELSE failure_reason END,
            captured_at = COALESCE($7, captured_at),
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        "#,
        payment_id,
        razorpay_payment_id,
        status,
        method,
        signature_verified,
        failure_reason,
        captured_at
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn lock_order_by_id_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
) -> Result<Option<crate::modules::orders::repo::OrderRow>, sqlx::Error> {
    sqlx::query_as!(
        crate::modules::orders::repo::OrderRow,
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
        FOR UPDATE
        "#,
        order_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_stock_reservations_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
) -> Result<Vec<StockReservationRow>, sqlx::Error> {
    sqlx::query_as!(
        StockReservationRow,
        r#"
        SELECT id, variant_id, quantity, status
        FROM stock_reservations
        WHERE order_id = $1
        ORDER BY variant_id ASC
        FOR UPDATE
        "#,
        order_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn commit_reserved_variant_stock_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    quantity: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE product_variants
        SET stock_qty = stock_qty - $2,
            reserved_qty = reserved_qty - $2,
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

pub async fn release_reserved_variant_stock_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    quantity: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE product_variants
        SET reserved_qty = GREATEST(0, reserved_qty - $2),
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

pub async fn mark_reservations_status_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    from_status: &str,
    to_status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE stock_reservations
        SET status = $3,
            updated_at = now()
        WHERE order_id = $1 AND status = $2
        "#,
        order_id,
        from_status,
        to_status
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn lock_order_variants_for_re_reserve_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_ids: &[Uuid],
) -> Result<Vec<VariantAvailabilityRow>, sqlx::Error> {
    sqlx::query_as!(
        VariantAvailabilityRow,
        r#"
        SELECT
            pv.id,
            pv.stock_qty,
            pv.reserved_qty,
            pv.is_active,
            p.status AS product_status
        FROM product_variants pv
        JOIN products p ON p.id = pv.product_id
        WHERE pv.id = ANY($1)
        ORDER BY pv.id ASC
        FOR UPDATE OF pv
        "#,
        variant_ids
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn deduct_available_variant_stock_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    quantity: i32,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE product_variants
        SET stock_qty = stock_qty - $2,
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

pub async fn upsert_committed_reservation_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    variant_id: Uuid,
    quantity: i32,
    expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO stock_reservations (order_id, variant_id, quantity, status, expires_at)
        VALUES ($1, $2, $3, 'committed', $4)
        ON CONFLICT (order_id, variant_id) DO UPDATE
            SET status = 'committed',
                updated_at = now()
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

pub async fn mark_order_paid_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    paid_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE orders
        SET status = 'paid',
            paid_at = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        order_id,
        paid_at
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn mark_order_expired_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE orders
        SET status = 'expired',
            expired_at = now(),
            updated_at = now()
        WHERE id = $1 AND status = 'pending'
        "#,
        order_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn mark_order_cancelled_tx(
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
        WHERE id = $1 AND status = 'pending'
        "#,
        order_id,
        reason
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn clear_user_cart_items_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM cart_items ci
        USING carts c
        WHERE ci.cart_id = c.id
          AND c.user_id = $1
        "#,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn allocate_invoice_seq_tx(
    tx: &mut Transaction<'_, Postgres>,
    fy_code: &str,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO invoice_counters (fy_code, last_seq)
        VALUES ($1, 1)
        ON CONFLICT (fy_code) DO UPDATE
            SET last_seq = invoice_counters.last_seq + 1,
                updated_at = now()
        RETURNING last_seq
        "#,
        fy_code
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_invoice_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
    fy_code: &str,
    seq_number: i32,
    invoice_number: &str,
    issued_at: OffsetDateTime,
    seller_legal_name: &str,
    seller_gstin: Option<&str>,
    seller_address: &str,
    seller_state_name: &str,
    seller_state_code: &str,
    buyer_name: &str,
    delivery_address_text: &str,
    place_of_supply_code: &str,
    supply_type: &str,
    taxable_total_paise: i64,
    cgst_paise: i64,
    sgst_paise: i64,
    igst_paise: i64,
    total_gst_paise: i64,
    grand_total_paise: i64,
    line_items_snapshot: &JsonValue,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO invoices (
            order_id, fy_code, seq_number, invoice_number, issued_at,
            seller_legal_name, seller_gstin, seller_address,
            seller_state_name, seller_state_code,
            buyer_name, delivery_address_text, place_of_supply_code, supply_type,
            taxable_total_paise, cgst_paise, sgst_paise, igst_paise,
            total_gst_paise, grand_total_paise, line_items_snapshot
        )
        VALUES (
            $1, $2, $3, $4, $5,
            $6, $7, $8,
            $9, $10,
            $11, $12, $13, $14,
            $15, $16, $17, $18,
            $19, $20, $21
        )
        ON CONFLICT (order_id) DO NOTHING
        "#,
        order_id,
        fy_code,
        seq_number,
        invoice_number,
        issued_at,
        seller_legal_name,
        seller_gstin,
        seller_address,
        seller_state_name,
        seller_state_code,
        buyer_name,
        delivery_address_text,
        place_of_supply_code,
        supply_type,
        taxable_total_paise,
        cgst_paise,
        sgst_paise,
        igst_paise,
        total_gst_paise,
        grand_total_paise,
        line_items_snapshot
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn insert_refund_tx(
    tx: &mut Transaction<'_, Postgres>,
    internal_refund_key: &str,
    order_id: Uuid,
    payment_id: Uuid,
    amount_paise: i64,
    reason: &str,
) -> Result<RefundRow, sqlx::Error> {
    sqlx::query_as!(
        RefundRow,
        r#"
        INSERT INTO refunds (
            internal_refund_key, order_id, payment_id, amount_paise, currency, reason, status
        )
        VALUES ($1, $2, $3, $4, 'INR', $5, 'pending')
        RETURNING
            id, internal_refund_key, order_id, payment_id, razorpay_refund_id,
            amount_paise, reason, status, failure_reason, processed_at, created_at
        "#,
        internal_refund_key,
        order_id,
        payment_id,
        amount_paise,
        reason
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn mark_refund_processed<'e, E>(
    exec: E,
    refund_id: Uuid,
    razorpay_refund_id: &str,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE refunds
        SET razorpay_refund_id = $2,
            status = 'processed',
            processed_at = now(),
            updated_at = now()
        WHERE id = $1
        "#,
        refund_id,
        razorpay_refund_id
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn mark_refund_failed<'e, E>(
    exec: E,
    refund_id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE refunds
        SET status = 'failed',
            failure_reason = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        refund_id,
        reason
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn insert_webhook_event_if_new(
    pool: &PgPool,
    event_id: &str,
    event_type: &str,
    payload: &JsonValue,
    signature_valid: bool,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO webhook_events (provider, event_id, event_type, payload, signature_valid, status)
        VALUES ('razorpay', $1, $2, $3, $4, 'queued')
        ON CONFLICT (provider, event_id) DO NOTHING
        RETURNING id
        "#,
        event_id,
        event_type,
        payload,
        signature_valid
    )
    .fetch_optional(pool)
    .await
}

pub async fn find_webhook_event<'e, E>(
    exec: E,
    id: Uuid,
) -> Result<Option<WebhookEventRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        WebhookEventRow,
        r#"
        SELECT id, event_id, event_type, payload, signature_valid, status
        FROM webhook_events
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(exec)
    .await
}

pub async fn mark_webhook_event_status<'e, E>(
    exec: E,
    id: Uuid,
    status: &str,
    error_message: &str,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE webhook_events
        SET status = $2,
            error_message = $3,
            processed_at = CASE WHEN $2 IN ('processed', 'ignored') THEN now() ELSE processed_at END
        WHERE id = $1
        "#,
        id,
        status,
        error_message
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn find_expired_pending_orders(
    pool: &PgPool,
    now: OffsetDateTime,
) -> Result<Vec<ExpiredPendingOrderRow>, sqlx::Error> {
    sqlx::query_as!(
        ExpiredPendingOrderRow,
        r#"
        SELECT
            o.id,
            o.order_number,
            (
                SELECT p.razorpay_order_id
                FROM payments p
                WHERE p.order_id = o.id
                ORDER BY p.created_at DESC
                LIMIT 1
            ) AS "razorpay_order_id?"
        FROM orders o
        WHERE o.status = 'pending'
          AND o.expires_at <= $1
        ORDER BY o.expires_at ASC
        LIMIT 25
        "#,
        now
    )
    .fetch_all(pool)
    .await
}

pub async fn find_pending_or_failed_refunds(pool: &PgPool) -> Result<Vec<RefundRow>, sqlx::Error> {
    sqlx::query_as!(
        RefundRow,
        r#"
        SELECT
            id, internal_refund_key, order_id, payment_id, razorpay_refund_id,
            amount_paise, reason, status, failure_reason, processed_at, created_at
        FROM refunds
        WHERE status IN ('pending', 'failed')
        ORDER BY created_at ASC
        LIMIT 25
        "#
    )
    .fetch_all(pool)
    .await
}

pub async fn find_payment_by_id<'e, E>(
    exec: E,
    payment_id: Uuid,
) -> Result<Option<PaymentRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        PaymentRow,
        r#"
        SELECT
            id, order_id, razorpay_order_id, razorpay_payment_id,
            amount_paise, currency, status, method, signature_verified,
            failure_reason, captured_at, created_at
        FROM payments
        WHERE id = $1
        "#,
        payment_id
    )
    .fetch_optional(exec)
    .await
}
