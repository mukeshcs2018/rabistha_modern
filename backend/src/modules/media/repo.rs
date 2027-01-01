use sqlx::{PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ProductMediaRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub color_name: Option<String>,
    pub status: String,
    pub error_message: String,
    pub alt_text: String,
    pub is_primary: bool,
    pub sort_order: i32,
    pub original_mime: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sm_path: Option<String>,
    pub md_path: Option<String>,
    pub lg_path: Option<String>,
    pub og_path: Option<String>,
    pub lg_bytes: Option<i64>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ReadyMediaRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub color_name: Option<String>,
    pub alt_text: String,
    pub is_primary: bool,
    pub sort_order: i32,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sm_path: Option<String>,
    pub md_path: Option<String>,
    pub lg_path: Option<String>,
    pub og_path: Option<String>,
}

pub async fn product_exists(pool: &PgPool, product_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT EXISTS(SELECT 1 FROM products WHERE id = $1)",
        product_id
    )
    .fetch_one(pool)
    .await
    .map(|opt| opt.unwrap_or(false))
}

pub async fn clear_primary_for_product_color_tx(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
    color_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE product_media
        SET is_primary = FALSE,
            updated_at = now()
        WHERE product_id = $1
          AND is_primary = TRUE
          AND COALESCE(LOWER(color_name), '') = COALESCE(LOWER($2), '')
        "#,
        product_id,
        color_name
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_processing_media_tx(
    tx: &mut Transaction<'_, Postgres>,
    media_id: Uuid,
    product_id: Uuid,
    color_name: Option<&str>,
    alt_text: &str,
    is_primary: bool,
    sort_order: i32,
    original_mime: &str,
    created_by: Uuid,
) -> Result<ProductMediaRow, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        INSERT INTO product_media (
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, created_by
        )
        VALUES ($1, $2, $3, 'processing', '', $4, $5, $6, $7, $8)
        RETURNING
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        "#,
        media_id,
        product_id,
        color_name,
        alt_text,
        is_primary,
        sort_order,
        original_mime,
        created_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn get_media_by_id(
    pool: &PgPool,
    media_id: Uuid,
) -> Result<Option<ProductMediaRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        SELECT
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        FROM product_media
        WHERE id = $1
        "#,
        media_id
    )
    .fetch_optional(pool)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn mark_media_ready(
    pool: &PgPool,
    media_id: Uuid,
    width: i32,
    height: i32,
    sm_path: &str,
    md_path: &str,
    lg_path: &str,
    og_path: &str,
    lg_bytes: i64,
) -> Result<Option<ProductMediaRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        UPDATE product_media
        SET status = 'ready',
            error_message = '',
            width = $2,
            height = $3,
            sm_path = $4,
            md_path = $5,
            lg_path = $6,
            og_path = $7,
            lg_bytes = $8,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        "#,
        media_id,
        width,
        height,
        sm_path,
        md_path,
        lg_path,
        og_path,
        lg_bytes
    )
    .fetch_optional(pool)
    .await
}

pub async fn mark_media_failed(
    pool: &PgPool,
    media_id: Uuid,
    error_message: &str,
) -> Result<Option<ProductMediaRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        UPDATE product_media
        SET status = 'failed',
            error_message = $2,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        "#,
        media_id,
        error_message
    )
    .fetch_optional(pool)
    .await
}

pub async fn update_media_tx(
    tx: &mut Transaction<'_, Postgres>,
    media_id: Uuid,
    color_name: Option<&str>,
    alt_text: &str,
    is_primary: bool,
    sort_order: i32,
) -> Result<ProductMediaRow, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        UPDATE product_media
        SET color_name = $2,
            alt_text = $3,
            is_primary = $4,
            sort_order = $5,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        "#,
        media_id,
        color_name,
        alt_text,
        is_primary,
        sort_order
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn list_media_for_product(
    pool: &PgPool,
    product_id: Uuid,
) -> Result<Vec<ProductMediaRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        SELECT
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        FROM product_media
        WHERE product_id = $1
        ORDER BY is_primary DESC, sort_order ASC, created_at ASC, id ASC
        "#,
        product_id
    )
    .fetch_all(pool)
    .await
}

pub async fn list_ready_media_for_products(
    pool: &PgPool,
    product_ids: &[Uuid],
) -> Result<Vec<ReadyMediaRow>, sqlx::Error> {
    if product_ids.is_empty() {
        return Ok(Vec::new());
    }

    sqlx::query_as!(
        ReadyMediaRow,
        r#"
        SELECT
            id, product_id, color_name, alt_text, is_primary, sort_order,
            width, height, sm_path, md_path, lg_path, og_path
        FROM product_media
        WHERE product_id = ANY($1)
          AND status = 'ready'
        ORDER BY product_id ASC, is_primary DESC, sort_order ASC, created_at ASC, id ASC
        "#,
        product_ids
    )
    .fetch_all(pool)
    .await
}

pub async fn list_ready_media_counts_for_products(
    pool: &PgPool,
    product_ids: &[Uuid],
) -> Result<Vec<(Uuid, i64)>, sqlx::Error> {
    if product_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT product_id, COUNT(*)::bigint AS "ready_count!"
        FROM product_media
        WHERE product_id = ANY($1)
          AND status = 'ready'
        GROUP BY product_id
        "#,
        product_ids
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| (r.product_id, r.ready_count))
        .collect())
}

pub async fn update_sort_order_tx(
    tx: &mut Transaction<'_, Postgres>,
    product_id: Uuid,
    media_id: Uuid,
    sort_order: i32,
) -> Result<u64, sqlx::Error> {
    let res = sqlx::query!(
        r#"
        UPDATE product_media
        SET sort_order = $3,
            updated_at = now()
        WHERE id = $1
          AND product_id = $2
        "#,
        media_id,
        product_id,
        sort_order
    )
    .execute(&mut **tx)
    .await?;
    Ok(res.rows_affected())
}

pub async fn delete_media_tx(
    tx: &mut Transaction<'_, Postgres>,
    media_id: Uuid,
) -> Result<Option<ProductMediaRow>, sqlx::Error> {
    sqlx::query_as!(
        ProductMediaRow,
        r#"
        DELETE FROM product_media
        WHERE id = $1
        RETURNING
            id, product_id, color_name, status, error_message, alt_text,
            is_primary, sort_order, original_mime, width, height,
            sm_path, md_path, lg_path, og_path, lg_bytes, created_at, updated_at
        "#,
        media_id
    )
    .fetch_optional(&mut **tx)
    .await
}
