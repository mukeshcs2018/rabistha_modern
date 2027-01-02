use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ReturnSettingsRow {
    pub return_window_days: i32,
    pub max_photos_per_return: i16,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct ReturnRequestRow {
    pub id: Uuid,
    pub return_number: String,
    pub order_id: Uuid,
    pub order_number: String,
    pub user_id: Uuid,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub reason_category: String,
    pub customer_note: String,
    pub admin_decision_reason: String,
    pub restock_items: bool,
    pub shipping_refund_paise: i64,
    pub refund_id: Option<Uuid>,
    pub credit_note_number: Option<String>,
    pub requested_at: OffsetDateTime,
    pub decided_at: Option<OffsetDateTime>,
    pub completed_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone)]
pub struct ReturnRequestItemRow {
    pub id: Uuid,
    pub order_item_id: Uuid,
    pub sku: String,
    pub product_title: String,
    pub color_name: String,
    pub size_code: String,
    pub is_custom_size: bool,
    pub quantity: i32,
    pub restock_qty: i32,
    pub unit_inclusive_paise: i64,
}

#[derive(Debug, Clone)]
pub struct ReturnPhotoRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub order_id: Uuid,
    pub return_request_id: Option<Uuid>,
    pub storage_key: String,
    pub storage_provider: String,
    pub content_type: String,
    pub byte_size: i64,
    pub verified: bool,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct ReturnRequestSummaryRow {
    pub id: Uuid,
    pub return_number: String,
    pub order_id: Uuid,
    pub order_number: String,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub reason_category: String,
    pub item_count: i64,
    pub photo_count: i64,
    pub requested_at: OffsetDateTime,
    pub decided_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone)]
pub struct ActiveReturnQtyRow {
    pub order_item_id: Uuid,
    pub requested_qty: i64,
}

pub async fn load_settings<'e, E>(exec: E) -> Result<ReturnSettingsRow, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnSettingsRow,
        r#"
        SELECT return_window_days, max_photos_per_return, updated_at
        FROM store_return_settings
        WHERE id = 1
        "#
    )
    .fetch_one(exec)
    .await
}

pub async fn update_settings_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_window_days: i32,
    max_photos_per_return: i16,
    updated_by: Uuid,
) -> Result<ReturnSettingsRow, sqlx::Error> {
    sqlx::query_as!(
        ReturnSettingsRow,
        r#"
        UPDATE store_return_settings
        SET return_window_days = $1,
            max_photos_per_return = $2,
            updated_by = $3,
            updated_at = now()
        WHERE id = 1
        RETURNING return_window_days, max_photos_per_return, updated_at
        "#,
        return_window_days,
        max_photos_per_return,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn count_staged_photos_for_order_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    order_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)::BIGINT AS "c!"
        FROM return_photos
        WHERE user_id = $1
          AND order_id = $2
          AND return_request_id IS NULL
          AND created_at > now() - interval '2 hours'
        "#,
        user_id,
        order_id
    )
    .fetch_one(&mut **tx)
    .await
}

pub struct NewStagedReturnPhoto<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub order_id: Uuid,
    pub storage_key: &'a str,
    pub storage_provider: &'a str,
    pub content_type: &'a str,
    pub byte_size: i64,
    pub verified: bool,
}

pub async fn insert_staged_photo_tx(
    tx: &mut Transaction<'_, Postgres>,
    photo: NewStagedReturnPhoto<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO return_photos (
            id, user_id, order_id, storage_key, storage_provider, content_type, byte_size, verified
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
        photo.id,
        photo.user_id,
        photo.order_id,
        photo.storage_key,
        photo.storage_provider,
        photo.content_type,
        photo.byte_size,
        photo.verified
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn find_staged_photos_for_user_order(
    pool: &PgPool,
    user_id: Uuid,
    order_id: Uuid,
    photo_ids: &[Uuid],
) -> Result<Vec<ReturnPhotoRow>, sqlx::Error> {
    sqlx::query_as!(
        ReturnPhotoRow,
        r#"
        SELECT
            id, user_id, order_id, return_request_id, storage_key,
            storage_provider, content_type, byte_size, verified, created_at
        FROM return_photos
        WHERE id = ANY($1)
          AND user_id = $2
          AND order_id = $3
          AND return_request_id IS NULL
        "#,
        photo_ids,
        user_id,
        order_id
    )
    .fetch_all(pool)
    .await
}

pub async fn lock_staged_photos_for_attach_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    order_id: Uuid,
    photo_ids: &[Uuid],
) -> Result<Vec<ReturnPhotoRow>, sqlx::Error> {
    sqlx::query_as!(
        ReturnPhotoRow,
        r#"
        SELECT
            id, user_id, order_id, return_request_id, storage_key,
            storage_provider, content_type, byte_size, verified, created_at
        FROM return_photos
        WHERE id = ANY($1)
          AND user_id = $2
          AND order_id = $3
          AND return_request_id IS NULL
        ORDER BY id ASC
        FOR UPDATE
        "#,
        photo_ids,
        user_id,
        order_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn attach_photos_to_return_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_request_id: Uuid,
    photo_ids: &[Uuid],
    verified_sizes: &[(Uuid, i64)],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE return_photos
        SET return_request_id = $1,
            verified = TRUE
        WHERE id = ANY($2)
        "#,
        return_request_id,
        photo_ids
    )
    .execute(&mut **tx)
    .await?;

    for (pid, size) in verified_sizes {
        sqlx::query!(
            r#"
            UPDATE return_photos
            SET byte_size = $2,
                verified = TRUE
            WHERE id = $1
            "#,
            pid,
            size
        )
        .execute(&mut **tx)
        .await?;
    }

    Ok(())
}

pub async fn load_active_requested_qtys_tx(
    tx: &mut Transaction<'_, Postgres>,
    order_id: Uuid,
) -> Result<Vec<ActiveReturnQtyRow>, sqlx::Error> {
    sqlx::query_as!(
        ActiveReturnQtyRow,
        r#"
        SELECT
            rri.order_item_id,
            COALESCE(SUM(rri.quantity)::BIGINT, 0) AS "requested_qty!"
        FROM return_request_items rri
        JOIN return_requests rr ON rr.id = rri.return_request_id
        WHERE rr.order_id = $1
          AND rr.status = 'requested'
        GROUP BY rri.order_item_id
        "#,
        order_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn load_active_requested_qtys<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<ActiveReturnQtyRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ActiveReturnQtyRow,
        r#"
        SELECT
            rri.order_item_id,
            COALESCE(SUM(rri.quantity)::BIGINT, 0) AS "requested_qty!"
        FROM return_request_items rri
        JOIN return_requests rr ON rr.id = rri.return_request_id
        WHERE rr.order_id = $1
          AND rr.status = 'requested'
        GROUP BY rri.order_item_id
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn insert_return_request_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_number: &str,
    order_id: Uuid,
    user_id: Uuid,
    reason_category: &str,
    customer_note: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO return_requests (
            return_number, order_id, user_id, status, reason_category, customer_note
        )
        VALUES ($1, $2, $3, 'requested', $4, $5)
        RETURNING id
        "#,
        return_number,
        order_id,
        user_id,
        reason_category,
        customer_note
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn insert_return_request_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_request_id: Uuid,
    order_item_id: Uuid,
    quantity: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO return_request_items (return_request_id, order_item_id, quantity)
        VALUES ($1, $2, $3)
        "#,
        return_request_id,
        order_item_id,
        quantity
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn find_return_by_id<'e, E>(
    exec: E,
    return_id: Uuid,
) -> Result<Option<ReturnRequestRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnRequestRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            rr.user_id, u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category, rr.customer_note, rr.admin_decision_reason,
            rr.restock_items, rr.shipping_refund_paise, rr.refund_id,
            cn.credit_note_number AS "credit_note_number?",
            rr.requested_at, rr.decided_at, rr.completed_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        LEFT JOIN credit_notes cn ON cn.refund_id = rr.refund_id
        WHERE rr.id = $1
        "#,
        return_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_return_for_user<'e, E>(
    exec: E,
    return_id: Uuid,
    user_id: Uuid,
) -> Result<Option<ReturnRequestRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnRequestRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            rr.user_id, u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category, rr.customer_note, rr.admin_decision_reason,
            rr.restock_items, rr.shipping_refund_paise, rr.refund_id,
            cn.credit_note_number AS "credit_note_number?",
            rr.requested_at, rr.decided_at, rr.completed_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        LEFT JOIN credit_notes cn ON cn.refund_id = rr.refund_id
        WHERE rr.id = $1 AND rr.user_id = $2
        "#,
        return_id,
        user_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn lock_return_for_decision_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_id: Uuid,
) -> Result<Option<ReturnRequestRow>, sqlx::Error> {
    sqlx::query_as!(
        ReturnRequestRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            rr.user_id, u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category, rr.customer_note, rr.admin_decision_reason,
            rr.restock_items, rr.shipping_refund_paise, rr.refund_id,
            cn.credit_note_number AS "credit_note_number?",
            rr.requested_at, rr.decided_at, rr.completed_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        LEFT JOIN credit_notes cn ON cn.refund_id = rr.refund_id
        WHERE rr.id = $1
        FOR UPDATE OF rr
        "#,
        return_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn load_return_items<'e, E>(
    exec: E,
    return_request_id: Uuid,
) -> Result<Vec<ReturnRequestItemRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnRequestItemRow,
        r#"
        SELECT
            rri.id, rri.order_item_id, oi.sku, oi.product_title,
            oi.color_name, oi.size_code, oi.is_custom_size,
            rri.quantity, rri.restock_qty, oi.unit_inclusive_paise
        FROM return_request_items rri
        JOIN order_items oi ON oi.id = rri.order_item_id
        WHERE rri.return_request_id = $1
        ORDER BY rri.created_at ASC, rri.id ASC
        "#,
        return_request_id
    )
    .fetch_all(exec)
    .await
}

pub async fn load_return_photos<'e, E>(
    exec: E,
    return_request_id: Uuid,
) -> Result<Vec<ReturnPhotoRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnPhotoRow,
        r#"
        SELECT
            id, user_id, order_id, return_request_id, storage_key,
            storage_provider, content_type, byte_size, verified, created_at
        FROM return_photos
        WHERE return_request_id = $1
        ORDER BY created_at ASC, id ASC
        "#,
        return_request_id
    )
    .fetch_all(exec)
    .await
}

pub async fn find_return_photo<'e, E>(
    exec: E,
    return_request_id: Uuid,
    photo_id: Uuid,
) -> Result<Option<ReturnPhotoRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnPhotoRow,
        r#"
        SELECT
            id, user_id, order_id, return_request_id, storage_key,
            storage_provider, content_type, byte_size, verified, created_at
        FROM return_photos
        WHERE id = $1 AND return_request_id = $2
        "#,
        photo_id,
        return_request_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn list_returns_for_user(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<ReturnRequestSummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        ReturnRequestSummaryRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category,
            COALESCE((SELECT SUM(rri.quantity)::BIGINT FROM return_request_items rri WHERE rri.return_request_id = rr.id), 0) AS "item_count!",
            COALESCE((SELECT COUNT(*)::BIGINT FROM return_photos rp WHERE rp.return_request_id = rr.id), 0) AS "photo_count!",
            rr.requested_at, rr.decided_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        WHERE rr.user_id = $1
        ORDER BY rr.requested_at DESC, rr.id DESC
        LIMIT 50
        "#,
        user_id
    )
    .fetch_all(pool)
    .await
}

pub async fn list_returns_for_order<'e, E>(
    exec: E,
    order_id: Uuid,
) -> Result<Vec<ReturnRequestSummaryRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ReturnRequestSummaryRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category,
            COALESCE((SELECT SUM(rri.quantity)::BIGINT FROM return_request_items rri WHERE rri.return_request_id = rr.id), 0) AS "item_count!",
            COALESCE((SELECT COUNT(*)::BIGINT FROM return_photos rp WHERE rp.return_request_id = rr.id), 0) AS "photo_count!",
            rr.requested_at, rr.decided_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        WHERE rr.order_id = $1
        ORDER BY rr.requested_at DESC, rr.id DESC
        "#,
        order_id
    )
    .fetch_all(exec)
    .await
}

pub async fn list_admin_returns(
    pool: &PgPool,
    status: Option<&str>,
    search: Option<&str>,
    cursor_ts: Option<OffsetDateTime>,
    cursor_id: Option<Uuid>,
    limit_plus_one: i64,
) -> Result<Vec<ReturnRequestSummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        ReturnRequestSummaryRow,
        r#"
        SELECT
            rr.id, rr.return_number, rr.order_id, o.order_number,
            u.full_name AS customer_name, u.email AS customer_email,
            rr.status, rr.reason_category,
            COALESCE((SELECT SUM(rri.quantity)::BIGINT FROM return_request_items rri WHERE rri.return_request_id = rr.id), 0) AS "item_count!",
            COALESCE((SELECT COUNT(*)::BIGINT FROM return_photos rp WHERE rp.return_request_id = rr.id), 0) AS "photo_count!",
            rr.requested_at, rr.decided_at
        FROM return_requests rr
        JOIN orders o ON o.id = rr.order_id
        JOIN users u ON u.id = rr.user_id
        WHERE ($1::TEXT IS NULL OR rr.status = $1)
          AND (
              $2::TEXT IS NULL
              OR rr.return_number ILIKE '%' || $2 || '%'
              OR o.order_number ILIKE '%' || $2 || '%'
              OR u.email ILIKE '%' || $2 || '%'
              OR u.full_name ILIKE '%' || $2 || '%'
          )
          AND (
              $3::TIMESTAMPTZ IS NULL
              OR (rr.requested_at, rr.id) < ($3, $4)
          )
        ORDER BY rr.requested_at DESC, rr.id DESC
        LIMIT $5
        "#,
        status,
        search,
        cursor_ts,
        cursor_id,
        limit_plus_one
    )
    .fetch_all(pool)
    .await
}

pub async fn mark_return_rejected_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_id: Uuid,
    admin_id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE return_requests
        SET status = 'rejected',
            admin_decision_reason = $2,
            decided_by = $3,
            decided_at = now(),
            updated_at = now()
        WHERE id = $1
        "#,
        return_id,
        reason,
        admin_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn claim_return_for_approval_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_id: Uuid,
    admin_id: Uuid,
    reason: &str,
    restock_items: bool,
    shipping_refund_paise: i64,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE return_requests
        SET status = 'approved',
            admin_decision_reason = $2,
            restock_items = $3,
            shipping_refund_paise = $4,
            decided_by = $5,
            decided_at = now(),
            updated_at = now()
        WHERE id = $1 AND status = 'requested'
        "#,
        return_id,
        reason,
        restock_items,
        shipping_refund_paise,
        admin_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() == 1)
}

#[allow(clippy::too_many_arguments)]
pub async fn mark_return_approved_or_completed_tx(
    tx: &mut Transaction<'_, Postgres>,
    return_id: Uuid,
    admin_id: Uuid,
    reason: &str,
    restock_items: bool,
    shipping_refund_paise: i64,
    refund_id: Uuid,
    completed: bool,
    restocked_order_item_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE return_requests
        SET status = CASE WHEN $7 THEN 'completed' ELSE 'approved' END,
            admin_decision_reason = $2,
            restock_items = $3,
            shipping_refund_paise = $4,
            refund_id = $5,
            decided_by = $6,
            decided_at = now(),
            completed_at = CASE WHEN $7 THEN now() ELSE NULL END,
            updated_at = now()
        WHERE id = $1
        "#,
        return_id,
        reason,
        restock_items,
        shipping_refund_paise,
        refund_id,
        admin_id,
        completed
    )
    .execute(&mut **tx)
    .await?;

    if !restocked_order_item_ids.is_empty() {
        sqlx::query!(
            r#"
            UPDATE return_request_items
            SET restock_qty = quantity
            WHERE return_request_id = $1
              AND order_item_id = ANY($2)
            "#,
            return_id,
            restocked_order_item_ids
        )
        .execute(&mut **tx)
        .await?;
    }

    Ok(())
}

pub async fn mark_return_completed_for_settled_refund<'e, E>(
    exec: E,
    refund_id: Uuid,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE return_requests
        SET status = 'completed',
            completed_at = now(),
            updated_at = now()
        WHERE refund_id = $1
          AND status = 'approved'
        "#,
        refund_id
    )
    .execute(exec)
    .await?;
    Ok(())
}
