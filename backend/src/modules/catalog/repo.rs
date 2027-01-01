use std::collections::BTreeMap;

use sqlx::{PgExecutor, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct CategoryRow {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub sort_order: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct ProductRow {
    pub id: Uuid,
    pub category_id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub fabric: String,
    pub embroidery: String,
    pub allow_custom_size: bool,
    pub is_featured: bool,
    pub status: String,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub care_instructions: String,
    pub country_of_origin: String,
    pub manufacturer_details: String,
    pub consumer_care_contact: String,
    pub manufacture_month_year: String,
    pub hsn_code: String,
    pub published_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct VariantRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub color_name: String,
    pub color_hex: String,
    pub size_code: String,
    pub price_paise: i64,
    pub mrp_paise: i64,
    pub stock_qty: i32,
    pub reserved_qty: i32,
    pub weight_grams: i32,
    pub length_cm: Option<i32>,
    pub width_cm: Option<i32>,
    pub height_cm: Option<i32>,
    pub is_active: bool,
    pub sort_order: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct PriceHistoryRow {
    pub id: Uuid,
    pub price_paise: i64,
    pub recorded_by: Option<Uuid>,
    pub recorded_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct PublicListingRow {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub category_slug: String,
    pub category_name: String,
    pub fabric: String,
    pub allow_custom_size: bool,
    pub is_featured: bool,
    pub published_at: OffsetDateTime,
    pub min_price_paise: i64,
}

#[derive(Debug, Clone)]
pub struct AdminProductListingRow {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub status: String,
    pub is_featured: bool,
    pub allow_custom_size: bool,
    pub generic_name: String,
    pub net_quantity: i16,
    pub material: String,
    pub care_instructions: String,
    pub country_of_origin: String,
    pub manufacturer_details: String,
    pub consumer_care_contact: String,
    pub manufacture_month_year: String,
    pub published_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub active_variant_count: i64,
    pub min_price_paise: Option<i64>,
}

pub async fn list_categories<'e, E>(
    exec: E,
    active_only: bool,
) -> Result<Vec<CategoryRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        CategoryRow,
        r#"
        SELECT id, slug, name, description, sort_order, is_active
        FROM categories
        WHERE ($1 = FALSE OR is_active = TRUE)
        ORDER BY sort_order ASC, name ASC
        "#,
        active_only
    )
    .fetch_all(exec)
    .await
}

pub async fn find_category_by_id<'e, E>(
    exec: E,
    category_id: Uuid,
) -> Result<Option<CategoryRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        CategoryRow,
        r#"
        SELECT id, slug, name, description, sort_order, is_active
        FROM categories
        WHERE id = $1
        "#,
        category_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn insert_category(
    tx: &mut Transaction<'_, Postgres>,
    slug: &str,
    name: &str,
    description: &str,
    sort_order: i32,
    is_active: bool,
) -> Result<CategoryRow, sqlx::Error> {
    sqlx::query_as!(
        CategoryRow,
        r#"
        INSERT INTO categories (slug, name, description, sort_order, is_active)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, slug, name, description, sort_order, is_active
        "#,
        slug,
        name,
        description,
        sort_order,
        is_active
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn update_category(
    tx: &mut Transaction<'_, Postgres>,
    category_id: Uuid,
    slug: &str,
    name: &str,
    description: &str,
    sort_order: i32,
    is_active: bool,
) -> Result<Option<CategoryRow>, sqlx::Error> {
    sqlx::query_as!(
        CategoryRow,
        r#"
        UPDATE categories
        SET slug = $2,
            name = $3,
            description = $4,
            sort_order = $5,
            is_active = $6,
            updated_at = now()
        WHERE id = $1
        RETURNING id, slug, name, description, sort_order, is_active
        "#,
        category_id,
        slug,
        name,
        description,
        sort_order,
        is_active
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn find_product_by_id<'e, E>(
    exec: E,
    product_id: Uuid,
) -> Result<Option<ProductRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ProductRow,
        r#"
        SELECT
            id, category_id, slug, title, subtitle, description, fabric, embroidery,
            allow_custom_size, is_featured, status, generic_name, net_quantity,
            material, care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, hsn_code,
            published_at, created_at, updated_at
        FROM products
        WHERE id = $1
        "#,
        product_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn lock_product_by_id(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
) -> Result<Option<ProductRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductRow,
        r#"
        SELECT
            id, category_id, slug, title, subtitle, description, fabric, embroidery,
            allow_custom_size, is_featured, status, generic_name, net_quantity,
            material, care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, hsn_code,
            published_at, created_at, updated_at
        FROM products
        WHERE id = $1
        FOR UPDATE
        "#,
        product_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn find_published_product_by_slug<'e, E>(
    exec: E,
    slug: &str,
) -> Result<Option<ProductRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        ProductRow,
        r#"
        SELECT
            p.id, p.category_id, p.slug, p.title, p.subtitle, p.description, p.fabric, p.embroidery,
            p.allow_custom_size, p.is_featured, p.status, p.generic_name, p.net_quantity,
            p.material, p.care_instructions, p.country_of_origin, p.manufacturer_details,
            p.consumer_care_contact, p.manufacture_month_year, p.hsn_code,
            p.published_at, p.created_at, p.updated_at
        FROM products p
        JOIN categories c ON c.id = p.category_id
        WHERE p.slug = $1
          AND p.status = 'published'
          AND c.is_active = TRUE
          AND EXISTS (
              SELECT 1 FROM product_variants v
              WHERE v.product_id = p.id AND v.is_active = TRUE
          )
        "#,
        slug
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_redirect_slug<'e, E>(
    exec: E,
    old_slug: &str,
) -> Result<Option<String>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        SELECT p.slug
        FROM product_slug_redirects r
        JOIN products p ON p.id = r.product_id
        JOIN categories c ON c.id = p.category_id
        WHERE r.old_slug = $1
          AND p.status = 'published'
          AND c.is_active = TRUE
        "#,
        old_slug
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_product(
    tx: &mut Transaction<'_, Postgres>,
    category_id: Uuid,
    slug: &str,
    title: &str,
    subtitle: &str,
    description: &str,
    fabric: &str,
    embroidery: &str,
    allow_custom_size: bool,
    is_featured: bool,
    generic_name: &str,
    net_quantity: i16,
    material: &str,
    care_instructions: &str,
    country_of_origin: &str,
    manufacturer_details: &str,
    consumer_care_contact: &str,
    manufacture_month_year: &str,
    hsn_code: &str,
) -> Result<ProductRow, sqlx::Error> {
    sqlx::query_as!(
        ProductRow,
        r#"
        INSERT INTO products (
            category_id, slug, title, subtitle, description, fabric, embroidery,
            allow_custom_size, is_featured, status, generic_name, net_quantity,
            material, care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, hsn_code
        )
        VALUES (
            $1, $2, $3, $4, $5, $6, $7,
            $8, $9, 'draft', $10, $11,
            $12, $13, $14, $15,
            $16, $17, $18
        )
        RETURNING
            id, category_id, slug, title, subtitle, description, fabric, embroidery,
            allow_custom_size, is_featured, status, generic_name, net_quantity,
            material, care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, hsn_code,
            published_at, created_at, updated_at
        "#,
        category_id,
        slug,
        title,
        subtitle,
        description,
        fabric,
        embroidery,
        allow_custom_size,
        is_featured,
        generic_name,
        net_quantity,
        material,
        care_instructions,
        country_of_origin,
        manufacturer_details,
        consumer_care_contact,
        manufacture_month_year,
        hsn_code
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_product(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
    category_id: Uuid,
    slug: &str,
    title: &str,
    subtitle: &str,
    description: &str,
    fabric: &str,
    embroidery: &str,
    allow_custom_size: bool,
    is_featured: bool,
    status: &str,
    generic_name: &str,
    net_quantity: i16,
    material: &str,
    care_instructions: &str,
    country_of_origin: &str,
    manufacturer_details: &str,
    consumer_care_contact: &str,
    manufacture_month_year: &str,
    hsn_code: &str,
    published_at: Option<OffsetDateTime>,
) -> Result<ProductRow, sqlx::Error> {
    sqlx::query_as!(
        ProductRow,
        r#"
        UPDATE products
        SET category_id = $2,
            slug = $3,
            title = $4,
            subtitle = $5,
            description = $6,
            fabric = $7,
            embroidery = $8,
            allow_custom_size = $9,
            is_featured = $10,
            status = $11,
            generic_name = $12,
            net_quantity = $13,
            material = $14,
            care_instructions = $15,
            country_of_origin = $16,
            manufacturer_details = $17,
            consumer_care_contact = $18,
            manufacture_month_year = $19,
            hsn_code = $20,
            published_at = $21,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, category_id, slug, title, subtitle, description, fabric, embroidery,
            allow_custom_size, is_featured, status, generic_name, net_quantity,
            material, care_instructions, country_of_origin, manufacturer_details,
            consumer_care_contact, manufacture_month_year, hsn_code,
            published_at, created_at, updated_at
        "#,
        product_id,
        category_id,
        slug,
        title,
        subtitle,
        description,
        fabric,
        embroidery,
        allow_custom_size,
        is_featured,
        status,
        generic_name,
        net_quantity,
        material,
        care_instructions,
        country_of_origin,
        manufacturer_details,
        consumer_care_contact,
        manufacture_month_year,
        hsn_code,
        published_at
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn record_slug_redirect(
    tx: &mut Transaction<'_, Postgres>,
    old_slug: &str,
    new_slug: &str,
    product_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM product_slug_redirects
        WHERE old_slug = $1
        "#,
        new_slug
    )
    .execute(&mut **tx)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO product_slug_redirects (old_slug, product_id)
        VALUES ($1, $2)
        ON CONFLICT (old_slug) DO UPDATE SET product_id = EXCLUDED.product_id
        "#,
        old_slug,
        product_id
    )
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub async fn list_variants_for_product<'e, E>(
    exec: E,
    product_id: Uuid,
    active_only: bool,
) -> Result<Vec<VariantRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        VariantRow,
        r#"
        SELECT
            id, product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, reserved_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order,
            created_at, updated_at
        FROM product_variants
        WHERE product_id = $1
          AND ($2 = FALSE OR is_active = TRUE)
        ORDER BY sort_order ASC, LOWER(color_name) ASC, created_at ASC
        "#,
        product_id,
        active_only
    )
    .fetch_all(exec)
    .await
}

pub async fn fetch_variants_for_products<'e, E>(
    exec: E,
    product_ids: &[Uuid],
    active_only: bool,
) -> Result<BTreeMap<Uuid, Vec<VariantRow>>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    if product_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let rows = sqlx::query_as!(
        VariantRow,
        r#"
        SELECT
            id, product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, reserved_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order,
            created_at, updated_at
        FROM product_variants
        WHERE product_id = ANY($1)
          AND ($2 = FALSE OR is_active = TRUE)
        ORDER BY sort_order ASC, LOWER(color_name) ASC, created_at ASC
        "#,
        product_ids,
        active_only
    )
    .fetch_all(exec)
    .await?;

    let mut grouped: BTreeMap<Uuid, Vec<VariantRow>> = BTreeMap::new();
    for row in rows {
        grouped.entry(row.product_id).or_default().push(row);
    }
    Ok(grouped)
}

pub async fn lock_variant_by_id(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
) -> Result<Option<VariantRow>, sqlx::Error> {
    sqlx::query_as!(
        VariantRow,
        r#"
        SELECT
            id, product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, reserved_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order,
            created_at, updated_at
        FROM product_variants
        WHERE id = $1
        FOR UPDATE
        "#,
        variant_id
    )
    .fetch_optional(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_variant(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
    sku: &str,
    color_name: &str,
    color_hex: &str,
    size_code: &str,
    price_paise: i64,
    mrp_paise: i64,
    stock_qty: i32,
    weight_grams: i32,
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
    is_active: bool,
    sort_order: i32,
) -> Result<VariantRow, sqlx::Error> {
    sqlx::query_as!(
        VariantRow,
        r#"
        INSERT INTO product_variants (
            product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING
            id, product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, reserved_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order,
            created_at, updated_at
        "#,
        product_id,
        sku,
        color_name,
        color_hex,
        size_code,
        price_paise,
        mrp_paise,
        stock_qty,
        weight_grams,
        length_cm,
        width_cm,
        height_cm,
        is_active,
        sort_order
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_variant(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    sku: &str,
    color_name: &str,
    color_hex: &str,
    size_code: &str,
    price_paise: i64,
    mrp_paise: i64,
    stock_qty: i32,
    weight_grams: i32,
    length_cm: Option<i32>,
    width_cm: Option<i32>,
    height_cm: Option<i32>,
    is_active: bool,
    sort_order: i32,
) -> Result<VariantRow, sqlx::Error> {
    sqlx::query_as!(
        VariantRow,
        r#"
        UPDATE product_variants
        SET sku = $2,
            color_name = $3,
            color_hex = $4,
            size_code = $5,
            price_paise = $6,
            mrp_paise = $7,
            stock_qty = $8,
            weight_grams = $9,
            length_cm = $10,
            width_cm = $11,
            height_cm = $12,
            is_active = $13,
            sort_order = $14,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, product_id, sku, color_name, color_hex, size_code,
            price_paise, mrp_paise, stock_qty, reserved_qty, weight_grams,
            length_cm, width_cm, height_cm, is_active, sort_order,
            created_at, updated_at
        "#,
        variant_id,
        sku,
        color_name,
        color_hex,
        size_code,
        price_paise,
        mrp_paise,
        stock_qty,
        weight_grams,
        length_cm,
        width_cm,
        height_cm,
        is_active,
        sort_order
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn insert_price_history(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
    price_paise: i64,
    recorded_by: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO variant_price_history (variant_id, price_paise, recorded_by)
        VALUES ($1, $2, $3)
        "#,
        variant_id,
        price_paise,
        recorded_by
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn list_price_history<'e, E>(
    exec: E,
    variant_id: Uuid,
) -> Result<Vec<PriceHistoryRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        PriceHistoryRow,
        r#"
        SELECT id, price_paise, recorded_by, recorded_at
        FROM variant_price_history
        WHERE variant_id = $1
        ORDER BY recorded_at DESC, id DESC
        LIMIT 50
        "#,
        variant_id
    )
    .fetch_all(exec)
    .await
}

/// Computes the lowest recorded price in the previous 30 days (excluding the latest price change entry) for each variant.
pub async fn fetch_prev_30d_lowest_prices<'e, E>(
    exec: E,
    variant_ids: &[Uuid],
    since: OffsetDateTime,
) -> Result<BTreeMap<Uuid, i64>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    if variant_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let rows = sqlx::query!(
        r#"
        WITH ranked AS (
            SELECT
                variant_id,
                price_paise,
                recorded_at,
                ROW_NUMBER() OVER (PARTITION BY variant_id ORDER BY recorded_at DESC, id DESC) AS rn
            FROM variant_price_history
            WHERE variant_id = ANY($1)
        )
        SELECT
            variant_id,
            MIN(price_paise) AS min_prev_price
        FROM ranked
        WHERE rn > 1 AND recorded_at >= $2
        GROUP BY variant_id
        "#,
        variant_ids,
        since
    )
    .fetch_all(exec)
    .await?;

    let mut map = BTreeMap::new();
    for row in rows {
        if let Some(min_price) = row.min_prev_price {
            map.insert(row.variant_id, min_price);
        }
    }
    Ok(map)
}

pub async fn count_active_variants_for_product(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM product_variants
        WHERE product_id = $1 AND is_active = TRUE
        "#,
        product_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

#[allow(clippy::too_many_arguments)]
pub async fn list_public_products_cursor<'e, E>(
    exec: E,
    sort_tag: &str,
    cursor_feat: Option<bool>,
    cursor_ts: Option<OffsetDateTime>,
    cursor_price: Option<i64>,
    cursor_id: Option<Uuid>,
    limit_plus_one: i64,
    category_slug: Option<&str>,
    color_lower: Option<&str>,
    size_code: Option<&str>,
    featured_only: Option<bool>,
    search_lower: Option<&str>,
) -> Result<Vec<PublicListingRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        PublicListingRow,
        r#"
        WITH filtered AS (
            SELECT
                p.id,
                p.slug,
                p.title,
                p.subtitle,
                c.slug AS category_slug,
                c.name AS category_name,
                p.fabric,
                p.allow_custom_size,
                p.is_featured,
                p.published_at,
                MIN(v.price_paise) AS min_price_paise
            FROM products p
            JOIN categories c ON c.id = p.category_id
            JOIN product_variants v ON v.product_id = p.id AND v.is_active = TRUE
            WHERE p.status = 'published'
              AND p.published_at IS NOT NULL
              AND c.is_active = TRUE
              AND ($7::text IS NULL OR c.slug = $7)
              AND ($10::boolean IS NULL OR p.is_featured = $10)
              AND (
                  $11::text IS NULL
                  OR STRPOS(LOWER(p.title), $11) > 0
                  OR STRPOS(LOWER(p.subtitle), $11) > 0
                  OR STRPOS(LOWER(p.fabric), $11) > 0
              )
              AND (
                  $8::text IS NULL
                  OR EXISTS (
                      SELECT 1 FROM product_variants vc
                      WHERE vc.product_id = p.id
                        AND vc.is_active = TRUE
                        AND LOWER(vc.color_name) = $8
                  )
              )
              AND (
                  $9::text IS NULL
                  OR EXISTS (
                      SELECT 1 FROM product_variants vs
                      WHERE vs.product_id = p.id
                        AND vs.is_active = TRUE
                        AND vs.size_code = $9
                  )
              )
            GROUP BY p.id, c.slug, c.name
        )
        SELECT
            id, slug, title, subtitle, category_slug, category_name,
            fabric, allow_custom_size, is_featured,
            published_at AS "published_at!",
            min_price_paise AS "min_price_paise!"
        FROM filtered
        WHERE (
            $5::uuid IS NULL
            OR ($1 = 'featured' AND (is_featured, published_at, id) < ($2, $3, $5))
            OR ($1 = 'newest' AND (published_at, id) < ($3, $5))
            OR ($1 = 'price_asc' AND (min_price_paise, id) > ($4, $5))
            OR ($1 = 'price_desc' AND (min_price_paise, id) < ($4, $5))
        )
        ORDER BY
            CASE WHEN $1 = 'featured' THEN is_featured END DESC NULLS LAST,
            CASE WHEN $1 IN ('featured', 'newest') THEN published_at END DESC NULLS LAST,
            CASE WHEN $1 = 'price_asc' THEN min_price_paise END ASC NULLS LAST,
            CASE WHEN $1 = 'price_desc' THEN min_price_paise END DESC NULLS LAST,
            CASE WHEN $1 = 'price_asc' THEN id END ASC NULLS LAST,
            id DESC
        LIMIT $6
        "#,
        sort_tag,
        cursor_feat,
        cursor_ts,
        cursor_price,
        cursor_id,
        limit_plus_one,
        category_slug,
        color_lower,
        size_code,
        featured_only,
        search_lower
    )
    .fetch_all(exec)
    .await
}

pub async fn list_admin_products_cursor<'e, E>(
    exec: E,
    cursor_ts: Option<OffsetDateTime>,
    cursor_id: Option<Uuid>,
    limit_plus_one: i64,
    status_filter: Option<&str>,
    category_id: Option<Uuid>,
    search_lower: Option<&str>,
) -> Result<Vec<AdminProductListingRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        AdminProductListingRow,
        r#"
        SELECT
            p.id,
            p.slug,
            p.title,
            p.category_id,
            c.name AS category_name,
            p.status,
            p.is_featured,
            p.allow_custom_size,
            p.generic_name,
            p.net_quantity,
            p.material,
            p.care_instructions,
            p.country_of_origin,
            p.manufacturer_details,
            p.consumer_care_contact,
            p.manufacture_month_year,
            p.published_at,
            p.created_at,
            p.updated_at,
            COALESCE(COUNT(v.id) FILTER (WHERE v.is_active = TRUE), 0) AS "active_variant_count!",
            MIN(v.price_paise) FILTER (WHERE v.is_active = TRUE) AS min_price_paise
        FROM products p
        JOIN categories c ON c.id = p.category_id
        LEFT JOIN product_variants v ON v.product_id = p.id
        WHERE (
                $1::timestamptz IS NULL
                OR (p.created_at, p.id) < ($1, $2)
            )
            AND ($3::text IS NULL OR p.status = $3)
            AND ($4::uuid IS NULL OR p.category_id = $4)
            AND (
                $5::text IS NULL
                OR STRPOS(LOWER(p.title), $5) > 0
                OR STRPOS(LOWER(p.slug), $5) > 0
            )
        GROUP BY p.id, c.name
        ORDER BY p.created_at DESC, p.id DESC
        LIMIT $6
        "#,
        cursor_ts,
        cursor_id,
        status_filter,
        category_id,
        search_lower,
        limit_plus_one
    )
    .fetch_all(exec)
    .await
}
