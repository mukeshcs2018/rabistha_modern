use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct WishlistJoinedRow {
    pub product_id: Uuid,
    pub preferred_variant_id: Option<Uuid>,
    pub added_at: OffsetDateTime,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub fabric: String,
    pub allow_custom_size: bool,
    pub category_name: String,
    pub preferred_color_name: Option<String>,
    pub preferred_color_hex: Option<String>,
    pub min_variant_id: Option<Uuid>,
    pub min_price_paise: i64,
    pub mrp_paise: i64,
    pub in_stock: bool,
}

pub async fn list_wishlist_items(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<WishlistJoinedRow>, sqlx::Error> {
    sqlx::query_as!(
        WishlistJoinedRow,
        r#"
        SELECT
            w.product_id,
            w.preferred_variant_id,
            w.created_at AS added_at,
            p.slug,
            p.title,
            p.subtitle,
            p.fabric,
            p.allow_custom_size,
            c.name AS category_name,
            pref.color_name AS "preferred_color_name?",
            pref.color_hex AS "preferred_color_hex?",
            agg.min_variant_id AS "min_variant_id?",
            COALESCE(agg.min_price_paise, 0) AS "min_price_paise!",
            COALESCE(agg.min_mrp_paise, 0) AS "mrp_paise!",
            COALESCE(agg.any_in_stock, FALSE) AS "in_stock!"
        FROM wishlists w
        JOIN products p ON p.id = w.product_id
        JOIN categories c ON c.id = p.category_id
        LEFT JOIN product_variants pref
            ON pref.id = w.preferred_variant_id
            AND pref.product_id = p.id
            AND pref.is_active = TRUE
        LEFT JOIN LATERAL (
            SELECT
                (ARRAY_AGG(pv.id ORDER BY pv.price_paise ASC, pv.sort_order ASC, pv.id ASC))[1] AS min_variant_id,
                MIN(pv.price_paise) AS min_price_paise,
                (ARRAY_AGG(pv.mrp_paise ORDER BY pv.price_paise ASC, pv.sort_order ASC, pv.id ASC))[1] AS min_mrp_paise,
                BOOL_OR((pv.stock_qty - pv.reserved_qty) > 0) AS any_in_stock
            FROM product_variants pv
            WHERE pv.product_id = p.id
              AND pv.is_active = TRUE
        ) agg ON TRUE
        WHERE w.user_id = $1
          AND p.status = 'published'
          AND c.is_active = TRUE
        ORDER BY w.created_at DESC, w.product_id ASC
        "#,
        user_id
    )
    .fetch_all(pool)
    .await
}

pub async fn published_product_exists(
    pool: &PgPool,
    product_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM products p
            JOIN categories c ON c.id = p.category_id
            WHERE p.id = $1
              AND p.status = 'published'
              AND c.is_active = TRUE
        )
        "#,
        product_id
    )
    .fetch_one(pool)
    .await
    .map(|opt| opt.unwrap_or(false))
}

pub async fn active_variant_belongs_to_product(
    pool: &PgPool,
    variant_id: Uuid,
    product_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM product_variants
            WHERE id = $1
              AND product_id = $2
              AND is_active = TRUE
        )
        "#,
        variant_id,
        product_id
    )
    .fetch_one(pool)
    .await
    .map(|opt| opt.unwrap_or(false))
}

pub async fn upsert_wishlist_item(
    pool: &PgPool,
    user_id: Uuid,
    product_id: Uuid,
    preferred_variant_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO wishlists (user_id, product_id, preferred_variant_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (user_id, product_id)
        DO UPDATE SET
            preferred_variant_id = COALESCE(EXCLUDED.preferred_variant_id, wishlists.preferred_variant_id)
        "#,
        user_id,
        product_id,
        preferred_variant_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_wishlist_item(
    pool: &PgPool,
    user_id: Uuid,
    product_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM wishlists WHERE user_id = $1 AND product_id = $2",
        user_id,
        product_id
    )
    .execute(pool)
    .await?;
    Ok(())
}
