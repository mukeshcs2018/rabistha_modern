use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ShippingSettingsRow {
    pub origin_pincode: String,
    pub origin_label: String,
    pub volumetric_divisor: i32,
    pub free_shipping_enabled: bool,
    pub free_shipping_threshold_paise: i64,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct ShippingRateRow {
    pub id: Uuid,
    pub zone_code: String,
    pub zone_name: String,
    pub base_500g_paise: i64,
    pub extra_500g_paise: i64,
    pub free_shipping_threshold_paise: Option<i64>,
    pub min_delivery_days: i32,
    pub max_delivery_days: i32,
    pub is_active: bool,
    pub sort_order: i32,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct PincodeJoinedRow {
    pub pincode: String,
    pub city: String,
    pub state: String,
    pub zone_id: Uuid,
    pub zone_code: String,
    pub zone_name: String,
    pub zone_base_500g_paise: i64,
    pub zone_extra_500g_paise: i64,
    pub zone_free_threshold_paise: Option<i64>,
    pub zone_min_delivery_days: i32,
    pub zone_max_delivery_days: i32,
    pub zone_is_active: bool,
    pub is_serviceable: bool,
    pub blocked_reason: String,
    pub base_500g_override_paise: Option<i64>,
    pub extra_500g_override_paise: Option<i64>,
    pub delivery_days_override_min: Option<i32>,
    pub delivery_days_override_max: Option<i32>,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct VariantWeightRow {
    pub price_paise: i64,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub is_active: bool,
    pub product_status: String,
    pub category_is_active: bool,
    pub allow_custom_size: bool,
    pub custom_base_price_paise: i64,
}

#[derive(Debug, Clone)]
pub struct CartShippingLineRow {
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<serde_json::Value>,
    pub price_paise: i64,
    pub custom_base_price_paise: i64,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
}

pub async fn load_settings<'e, E>(exec: E) -> Result<Option<ShippingSettingsRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ShippingSettingsRow,
        r#"
        SELECT
            origin_pincode, origin_label, volumetric_divisor,
            free_shipping_enabled, free_shipping_threshold_paise, updated_at
        FROM shipping_settings
        WHERE id = 1
        "#
    )
    .fetch_optional(exec)
    .await
}

pub async fn update_settings_tx(
    tx: &mut Transaction<'_, Postgres>,
    origin_pincode: &str,
    origin_label: &str,
    volumetric_divisor: i32,
    free_shipping_enabled: bool,
    free_shipping_threshold_paise: i64,
    updated_by: Uuid,
) -> Result<ShippingSettingsRow, sqlx::Error> {
    sqlx::query_as!(
        ShippingSettingsRow,
        r#"
        UPDATE shipping_settings
        SET origin_pincode = $1,
            origin_label = $2,
            volumetric_divisor = $3,
            free_shipping_enabled = $4,
            free_shipping_threshold_paise = $5,
            updated_by = $6,
            updated_at = now()
        WHERE id = 1
        RETURNING
            origin_pincode, origin_label, volumetric_divisor,
            free_shipping_enabled, free_shipping_threshold_paise, updated_at
        "#,
        origin_pincode,
        origin_label,
        volumetric_divisor,
        free_shipping_enabled,
        free_shipping_threshold_paise,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn list_zones(pool: &PgPool) -> Result<Vec<ShippingRateRow>, sqlx::Error> {
    sqlx::query_as!(
        ShippingRateRow,
        r#"
        SELECT
            id, zone_code, zone_name, base_500g_paise, extra_500g_paise,
            free_shipping_threshold_paise, min_delivery_days, max_delivery_days,
            is_active, sort_order, updated_at
        FROM shipping_rates
        ORDER BY sort_order ASC, zone_name ASC, id ASC
        "#
    )
    .fetch_all(pool)
    .await
}

pub async fn find_zone_by_id<'e, E>(
    exec: E,
    zone_id: Uuid,
) -> Result<Option<ShippingRateRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ShippingRateRow,
        r#"
        SELECT
            id, zone_code, zone_name, base_500g_paise, extra_500g_paise,
            free_shipping_threshold_paise, min_delivery_days, max_delivery_days,
            is_active, sort_order, updated_at
        FROM shipping_rates
        WHERE id = $1
        "#,
        zone_id
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_zone_tx(
    tx: &mut Transaction<'_, Postgres>,
    zone_code: &str,
    zone_name: &str,
    base_500g_paise: i64,
    extra_500g_paise: i64,
    free_shipping_threshold_paise: Option<i64>,
    min_delivery_days: i32,
    max_delivery_days: i32,
    is_active: bool,
    sort_order: i32,
    updated_by: Uuid,
) -> Result<ShippingRateRow, sqlx::Error> {
    sqlx::query_as!(
        ShippingRateRow,
        r#"
        INSERT INTO shipping_rates (
            zone_code, zone_name, base_500g_paise, extra_500g_paise,
            free_shipping_threshold_paise, min_delivery_days, max_delivery_days,
            is_active, sort_order, updated_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING
            id, zone_code, zone_name, base_500g_paise, extra_500g_paise,
            free_shipping_threshold_paise, min_delivery_days, max_delivery_days,
            is_active, sort_order, updated_at
        "#,
        zone_code,
        zone_name,
        base_500g_paise,
        extra_500g_paise,
        free_shipping_threshold_paise,
        min_delivery_days,
        max_delivery_days,
        is_active,
        sort_order,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_zone_tx(
    tx: &mut Transaction<'_, Postgres>,
    zone_id: Uuid,
    zone_name: &str,
    base_500g_paise: i64,
    extra_500g_paise: i64,
    free_shipping_threshold_paise: Option<i64>,
    min_delivery_days: i32,
    max_delivery_days: i32,
    is_active: bool,
    sort_order: i32,
    updated_by: Uuid,
) -> Result<ShippingRateRow, sqlx::Error> {
    sqlx::query_as!(
        ShippingRateRow,
        r#"
        UPDATE shipping_rates
        SET zone_name = $2,
            base_500g_paise = $3,
            extra_500g_paise = $4,
            free_shipping_threshold_paise = $5,
            min_delivery_days = $6,
            max_delivery_days = $7,
            is_active = $8,
            sort_order = $9,
            updated_by = $10,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, zone_code, zone_name, base_500g_paise, extra_500g_paise,
            free_shipping_threshold_paise, min_delivery_days, max_delivery_days,
            is_active, sort_order, updated_at
        "#,
        zone_id,
        zone_name,
        base_500g_paise,
        extra_500g_paise,
        free_shipping_threshold_paise,
        min_delivery_days,
        max_delivery_days,
        is_active,
        sort_order,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn find_pincode_joined<'e, E>(
    exec: E,
    pincode: &str,
) -> Result<Option<PincodeJoinedRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        PincodeJoinedRow,
        r#"
        SELECT
            p.pincode,
            p.city,
            p.state,
            p.zone_id,
            sr.zone_code,
            sr.zone_name,
            sr.base_500g_paise AS zone_base_500g_paise,
            sr.extra_500g_paise AS zone_extra_500g_paise,
            sr.free_shipping_threshold_paise AS zone_free_threshold_paise,
            sr.min_delivery_days AS zone_min_delivery_days,
            sr.max_delivery_days AS zone_max_delivery_days,
            sr.is_active AS zone_is_active,
            p.is_serviceable,
            p.blocked_reason,
            p.base_500g_override_paise,
            p.extra_500g_override_paise,
            p.delivery_days_override_min,
            p.delivery_days_override_max,
            p.updated_at
        FROM pincodes p
        JOIN shipping_rates sr ON sr.id = p.zone_id
        WHERE p.pincode = $1
        "#,
        pincode
    )
    .fetch_optional(exec)
    .await
}

pub async fn list_pincodes_filtered(
    pool: &PgPool,
    q: Option<&str>,
    zone_id: Option<Uuid>,
    serviceable: Option<bool>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<PincodeJoinedRow>, i64), sqlx::Error> {
    let total = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM pincodes p
        WHERE ($1::TEXT IS NULL OR p.pincode ILIKE $1 OR p.city ILIKE $1 OR p.state ILIKE $1)
          AND ($2::UUID IS NULL OR p.zone_id = $2)
          AND ($3::BOOL IS NULL OR p.is_serviceable = $3)
        "#,
        q,
        zone_id,
        serviceable
    )
    .fetch_one(pool)
    .await?
    .unwrap_or(0);

    let rows = sqlx::query_as!(
        PincodeJoinedRow,
        r#"
        SELECT
            p.pincode,
            p.city,
            p.state,
            p.zone_id,
            sr.zone_code,
            sr.zone_name,
            sr.base_500g_paise AS zone_base_500g_paise,
            sr.extra_500g_paise AS zone_extra_500g_paise,
            sr.free_shipping_threshold_paise AS zone_free_threshold_paise,
            sr.min_delivery_days AS zone_min_delivery_days,
            sr.max_delivery_days AS zone_max_delivery_days,
            sr.is_active AS zone_is_active,
            p.is_serviceable,
            p.blocked_reason,
            p.base_500g_override_paise,
            p.extra_500g_override_paise,
            p.delivery_days_override_min,
            p.delivery_days_override_max,
            p.updated_at
        FROM pincodes p
        JOIN shipping_rates sr ON sr.id = p.zone_id
        WHERE ($1::TEXT IS NULL OR p.pincode ILIKE $1 OR p.city ILIKE $1 OR p.state ILIKE $1)
          AND ($2::UUID IS NULL OR p.zone_id = $2)
          AND ($3::BOOL IS NULL OR p.is_serviceable = $3)
        ORDER BY p.pincode ASC
        LIMIT $4 OFFSET $5
        "#,
        q,
        zone_id,
        serviceable,
        limit,
        offset
    )
    .fetch_all(pool)
    .await?;

    Ok((rows, total))
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_pincode_tx(
    tx: &mut Transaction<'_, Postgres>,
    pincode: &str,
    city: &str,
    state: &str,
    zone_id: Uuid,
    is_serviceable: bool,
    blocked_reason: &str,
    base_500g_override_paise: Option<i64>,
    extra_500g_override_paise: Option<i64>,
    delivery_days_override_min: Option<i32>,
    delivery_days_override_max: Option<i32>,
    updated_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO pincodes (
            pincode, city, state, zone_id, is_serviceable, blocked_reason,
            base_500g_override_paise, extra_500g_override_paise,
            delivery_days_override_min, delivery_days_override_max, updated_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        ON CONFLICT (pincode) DO UPDATE SET
            city = EXCLUDED.city,
            state = EXCLUDED.state,
            zone_id = EXCLUDED.zone_id,
            is_serviceable = EXCLUDED.is_serviceable,
            blocked_reason = EXCLUDED.blocked_reason,
            base_500g_override_paise = EXCLUDED.base_500g_override_paise,
            extra_500g_override_paise = EXCLUDED.extra_500g_override_paise,
            delivery_days_override_min = EXCLUDED.delivery_days_override_min,
            delivery_days_override_max = EXCLUDED.delivery_days_override_max,
            updated_by = EXCLUDED.updated_by,
            updated_at = now()
        "#,
        pincode,
        city,
        state,
        zone_id,
        is_serviceable,
        blocked_reason,
        base_500g_override_paise,
        extra_500g_override_paise,
        delivery_days_override_min,
        delivery_days_override_max,
        updated_by
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn load_variant_for_shipping_quote(
    pool: &PgPool,
    variant_id: Uuid,
) -> Result<Option<VariantWeightRow>, sqlx::Error> {
    sqlx::query_as!(
        VariantWeightRow,
        r#"
        SELECT
            pv.price_paise,
            pv.weight_grams,
            pv.length_cm,
            pv.width_cm,
            pv.height_cm,
            pv.is_active,
            p.status AS product_status,
            c.is_active AS category_is_active,
            p.allow_custom_size,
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
        FROM product_variants pv
        JOIN products p ON p.id = pv.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE pv.id = $1
        "#,
        variant_id
    )
    .fetch_optional(pool)
    .await
}

pub async fn load_cart_shipping_lines(
    pool: &PgPool,
    cart_id: Uuid,
) -> Result<Vec<CartShippingLineRow>, sqlx::Error> {
    sqlx::query_as!(
        CartShippingLineRow,
        r#"
        SELECT
            ci.quantity,
            ci.is_custom_size,
            ci.custom_measurements,
            pv.price_paise,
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
            ) AS "custom_base_price_paise!",
            pv.weight_grams,
            pv.length_cm,
            pv.width_cm,
            pv.height_cm
        FROM cart_items ci
        JOIN product_variants pv ON pv.id = ci.variant_id
        JOIN products p ON p.id = pv.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE ci.cart_id = $1
          AND pv.is_active = TRUE
          AND p.status = 'published'
          AND c.is_active = TRUE
        "#,
        cart_id
    )
    .fetch_all(pool)
    .await
}
