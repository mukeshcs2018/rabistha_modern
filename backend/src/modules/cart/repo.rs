use serde_json::Value as JsonValue;
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct CartRow {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct JoinedCartItemRow {
    pub id: Uuid,
    pub cart_id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_code: String,
    pub price_paise: i64,
    pub mrp_paise: i64,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub variant_is_active: bool,
    pub product_id: Uuid,
    pub product_slug: String,
    pub product_title: String,
    pub product_status: String,
    pub allow_custom_size: bool,
    pub category_name: String,
    pub category_is_active: bool,
    pub custom_base_price_paise: i64,
}

#[derive(Debug, Clone)]
pub struct VariantTargetRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub color_name: String,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub is_active: bool,
    pub product_status: String,
    pub allow_custom_size: bool,
    pub category_is_active: bool,
    pub canonical_variant_id: Uuid,
}

#[derive(Debug, Clone)]
pub struct CartItemLockRow {
    pub id: Uuid,
    pub cart_id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub variant_is_active: bool,
    pub product_status: String,
    pub allow_custom_size: bool,
    pub category_is_active: bool,
}

#[derive(Debug, Clone)]
pub struct MergeGuestItemRow {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
    pub stock_qty: i32,
    pub reserved_qty: i32,
}

#[derive(Debug, Clone)]
pub struct MergeUserItemRow {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub custom_note: String,
}

#[derive(Debug, Clone)]
pub struct MeasurementProfileRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub label: String,
    pub bust_in: f64,
    pub waist_in: f64,
    pub hip_in: f64,
    pub shoulder_in: f64,
    pub sleeve_length_in: f64,
    pub top_length_in: f64,
    pub bottom_length_in: f64,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub async fn find_active_cart_by_user<'e, E>(
    exec: E,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<CartRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        CartRow,
        r#"
        SELECT id, user_id, expires_at
        FROM carts
        WHERE user_id = $1 AND expires_at > $2
        "#,
        user_id,
        now
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_active_cart_by_guest_hash<'e, E>(
    exec: E,
    guest_token_hash: &[u8; 32],
    now: OffsetDateTime,
) -> Result<Option<CartRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        CartRow,
        r#"
        SELECT id, user_id, expires_at
        FROM carts
        WHERE guest_token_hash = $1 AND expires_at > $2
        "#,
        guest_token_hash.as_slice(),
        now
    )
    .fetch_optional(exec)
    .await
}

pub async fn touch_cart_expiry<'e, E>(
    exec: E,
    cart_id: Uuid,
    new_expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE carts
        SET expires_at = GREATEST(expires_at, $2),
            updated_at = now()
        WHERE id = $1
        "#,
        cart_id,
        new_expires_at
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn get_or_create_user_cart_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    expires_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        INSERT INTO carts (user_id, expires_at)
        VALUES ($1, $2)
        ON CONFLICT (user_id) WHERE user_id IS NOT NULL
        DO UPDATE SET expires_at = GREATEST(carts.expires_at, EXCLUDED.expires_at),
                      updated_at = now()
        RETURNING id
        "#,
        user_id,
        expires_at
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.id)
}

pub async fn get_or_create_guest_cart_tx(
    tx: &mut Transaction<'_, Postgres>,
    guest_token_hash: &[u8; 32],
    expires_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        INSERT INTO carts (guest_token_hash, expires_at)
        VALUES ($1, $2)
        ON CONFLICT (guest_token_hash) WHERE guest_token_hash IS NOT NULL
        DO UPDATE SET expires_at = GREATEST(carts.expires_at, EXCLUDED.expires_at),
                      updated_at = now()
        RETURNING id
        "#,
        guest_token_hash.as_slice(),
        expires_at
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.id)
}

pub async fn delete_cart_by_id(pool: &PgPool, cart_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM carts WHERE id = $1", cart_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn prune_expired_carts(pool: &PgPool, now: OffsetDateTime) -> Result<u64, sqlx::Error> {
    let res = sqlx::query!("DELETE FROM carts WHERE expires_at <= $1", now)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

pub async fn count_cart_lines_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT COUNT(*) FROM cart_items WHERE cart_id = $1",
        cart_id
    )
    .fetch_one(&mut **tx)
    .await
    .map(|opt| opt.unwrap_or(0))
}

pub async fn load_variant_target_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
) -> Result<Option<VariantTargetRow>, sqlx::Error> {
    sqlx::query_as!(
        VariantTargetRow,
        r#"
        SELECT
            pv.id,
            pv.product_id,
            pv.color_name,
            pv.stock_qty,
            pv.reserved_qty,
            pv.is_active,
            p.status AS product_status,
            p.allow_custom_size,
            c.is_active AS category_is_active,
            COALESCE(
                (
                    SELECT v2.id
                    FROM product_variants v2
                    WHERE v2.product_id = pv.product_id
                      AND LOWER(v2.color_name) = LOWER(pv.color_name)
                      AND v2.is_active = TRUE
                    ORDER BY
                        CASE v2.size_code
                            WHEN 'S' THEN 1
                            WHEN 'M' THEN 2
                            WHEN 'L' THEN 3
                            WHEN 'XL' THEN 4
                            WHEN 'XS' THEN 5
                            WHEN 'FREE' THEN 6
                            ELSE 7
                        END ASC,
                        v2.sort_order ASC,
                        v2.created_at ASC
                    LIMIT 1
                ),
                pv.id
            ) AS "canonical_variant_id!"
        FROM product_variants pv
        JOIN products p ON p.id = pv.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE pv.id = $1
        FOR UPDATE OF pv
        "#,
        variant_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn find_standard_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
    variant_id: Uuid,
) -> Result<Option<(Uuid, i32)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT id, quantity
        FROM cart_items
        WHERE cart_id = $1 AND variant_id = $2 AND is_custom_size = FALSE
        FOR UPDATE
        "#,
        cart_id,
        variant_id
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|r| (r.id, r.quantity)))
}

pub async fn find_matching_custom_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
    variant_id: Uuid,
    measurements: &JsonValue,
    custom_note: &str,
) -> Result<Option<(Uuid, i32)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT id, quantity
        FROM cart_items
        WHERE cart_id = $1
          AND variant_id = $2
          AND is_custom_size = TRUE
          AND custom_measurements = $3
          AND custom_note = $4
        FOR UPDATE
        "#,
        cart_id,
        variant_id,
        measurements,
        custom_note
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|r| (r.id, r.quantity)))
}

pub async fn insert_cart_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
    variant_id: Uuid,
    quantity: i32,
    is_custom_size: bool,
    custom_measurements: Option<&JsonValue>,
    custom_note: &str,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        INSERT INTO cart_items (
            cart_id, variant_id, quantity, is_custom_size, custom_measurements, custom_note
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
        cart_id,
        variant_id,
        quantity,
        is_custom_size,
        custom_measurements,
        custom_note
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.id)
}

pub async fn lock_cart_item_for_owner_tx(
    tx: &mut Transaction<'_, Postgres>,
    item_id: Uuid,
    cart_id: Uuid,
) -> Result<Option<CartItemLockRow>, sqlx::Error> {
    sqlx::query_as!(
        CartItemLockRow,
        r#"
        SELECT
            ci.id,
            ci.cart_id,
            ci.variant_id,
            ci.quantity,
            ci.is_custom_size,
            ci.custom_measurements,
            ci.custom_note,
            pv.stock_qty,
            pv.reserved_qty,
            pv.is_active AS variant_is_active,
            p.status AS product_status,
            p.allow_custom_size,
            c.is_active AS category_is_active
        FROM cart_items ci
        JOIN product_variants pv ON pv.id = ci.variant_id
        JOIN products p ON p.id = pv.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE ci.id = $1 AND ci.cart_id = $2
        FOR UPDATE OF ci
        "#,
        item_id,
        cart_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn update_cart_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    item_id: Uuid,
    quantity: i32,
    custom_measurements: Option<&JsonValue>,
    custom_note: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE cart_items
        SET quantity = $2,
            custom_measurements = $3,
            custom_note = $4,
            updated_at = now()
        WHERE id = $1
        "#,
        item_id,
        quantity,
        custom_measurements,
        custom_note
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn delete_cart_item_for_owner_tx(
    tx: &mut Transaction<'_, Postgres>,
    item_id: Uuid,
    cart_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        "DELETE FROM cart_items WHERE id = $1 AND cart_id = $2",
        item_id,
        cart_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn load_cart_items_joined<'e, E>(
    exec: E,
    cart_id: Uuid,
) -> Result<Vec<JoinedCartItemRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        JoinedCartItemRow,
        r#"
        SELECT
            ci.id,
            ci.cart_id,
            ci.variant_id,
            ci.quantity,
            ci.is_custom_size,
            ci.custom_measurements,
            ci.custom_note,
            pv.sku,
            pv.color_name,
            pv.color_hex,
            pv.size_code,
            pv.price_paise,
            pv.mrp_paise,
            pv.stock_qty,
            pv.reserved_qty,
            pv.is_active AS variant_is_active,
            p.id AS product_id,
            p.slug AS product_slug,
            p.title AS product_title,
            p.status AS product_status,
            p.allow_custom_size,
            c.name AS category_name,
            c.is_active AS category_is_active,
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
        ORDER BY ci.created_at ASC, ci.id ASC
        "#,
        cart_id
    )
    .fetch_all(exec)
    .await
}

pub async fn lock_cart_by_guest_hash_tx(
    tx: &mut Transaction<'_, Postgres>,
    guest_token_hash: &[u8; 32],
) -> Result<Option<CartRow>, sqlx::Error> {
    sqlx::query_as!(
        CartRow,
        r#"
        SELECT id, user_id, expires_at
        FROM carts
        WHERE guest_token_hash = $1
        FOR UPDATE
        "#,
        guest_token_hash.as_slice()
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_cart_by_user_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<Option<CartRow>, sqlx::Error> {
    sqlx::query_as!(
        CartRow,
        r#"
        SELECT id, user_id, expires_at
        FROM carts
        WHERE user_id = $1
        FOR UPDATE
        "#,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn assign_guest_cart_to_user_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
    user_id: Uuid,
    expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE carts
        SET user_id = $2,
            guest_token_hash = NULL,
            expires_at = GREATEST(expires_at, $3),
            updated_at = now()
        WHERE id = $1
        "#,
        cart_id,
        user_id,
        expires_at
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn load_merge_guest_items_tx(
    tx: &mut Transaction<'_, Postgres>,
    guest_cart_id: Uuid,
) -> Result<Vec<MergeGuestItemRow>, sqlx::Error> {
    sqlx::query_as!(
        MergeGuestItemRow,
        r#"
        SELECT
            ci.id,
            ci.variant_id,
            ci.quantity,
            ci.is_custom_size,
            ci.custom_measurements,
            ci.custom_note,
            pv.stock_qty,
            pv.reserved_qty
        FROM cart_items ci
        JOIN product_variants pv ON pv.id = ci.variant_id
        WHERE ci.cart_id = $1
        ORDER BY ci.created_at ASC, ci.id ASC
        FOR UPDATE OF ci
        "#,
        guest_cart_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn load_merge_user_items_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_cart_id: Uuid,
) -> Result<Vec<MergeUserItemRow>, sqlx::Error> {
    sqlx::query_as!(
        MergeUserItemRow,
        r#"
        SELECT
            id,
            variant_id,
            quantity,
            is_custom_size,
            custom_measurements,
            custom_note
        FROM cart_items
        WHERE cart_id = $1
        ORDER BY created_at ASC, id ASC
        FOR UPDATE
        "#,
        user_cart_id
    )
    .fetch_all(&mut **tx)
    .await
}

pub async fn set_item_quantity_tx(
    tx: &mut Transaction<'_, Postgres>,
    item_id: Uuid,
    quantity: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE cart_items
        SET quantity = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        item_id,
        quantity
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn move_item_to_cart_tx(
    tx: &mut Transaction<'_, Postgres>,
    item_id: Uuid,
    target_cart_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE cart_items
        SET cart_id = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        item_id,
        target_cart_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn delete_cart_tx(
    tx: &mut Transaction<'_, Postgres>,
    cart_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM carts WHERE id = $1", cart_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn list_measurement_profiles(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<MeasurementProfileRow>, sqlx::Error> {
    sqlx::query_as!(
        MeasurementProfileRow,
        r#"
        SELECT
            id, user_id, label,
            bust_in, waist_in, hip_in, shoulder_in,
            sleeve_length_in, top_length_in, bottom_length_in,
            created_at, updated_at
        FROM customer_measurements
        WHERE user_id = $1
        ORDER BY updated_at DESC, id DESC
        "#,
        user_id
    )
    .fetch_all(pool)
    .await
}

pub async fn count_measurement_profiles_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT COUNT(*) FROM customer_measurements WHERE user_id = $1",
        user_id
    )
    .fetch_one(&mut **tx)
    .await
    .map(|opt| opt.unwrap_or(0))
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_measurement_profile_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    label: &str,
    bust_in: f64,
    waist_in: f64,
    hip_in: f64,
    shoulder_in: f64,
    sleeve_length_in: f64,
    top_length_in: f64,
    bottom_length_in: f64,
) -> Result<MeasurementProfileRow, sqlx::Error> {
    sqlx::query_as!(
        MeasurementProfileRow,
        r#"
        INSERT INTO customer_measurements (
            user_id, label, bust_in, waist_in, hip_in, shoulder_in,
            sleeve_length_in, top_length_in, bottom_length_in
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING
            id, user_id, label,
            bust_in, waist_in, hip_in, shoulder_in,
            sleeve_length_in, top_length_in, bottom_length_in,
            created_at, updated_at
        "#,
        user_id,
        label,
        bust_in,
        waist_in,
        hip_in,
        shoulder_in,
        sleeve_length_in,
        top_length_in,
        bottom_length_in
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn delete_measurement_profile(
    pool: &PgPool,
    profile_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query!(
        "DELETE FROM customer_measurements WHERE id = $1 AND user_id = $2",
        profile_id,
        user_id
    )
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}
