use serde_json::Value as JsonValue;
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StoreTaxSettingsRow {
    pub legal_name: String,
    pub gstin: Option<String>,
    pub registered_address: String,
    pub seller_state_name: String,
    pub seller_state_code: String,
    pub default_hsn_code: String,
    pub invoice_prefix: String,
    pub shipping_tax_mode: String,
    pub custom_work_tax_mode: String,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct TaxRuleRow {
    pub id: Uuid,
    pub rule_code: String,
    pub title: String,
    pub hsn_code: String,
    pub threshold_taxable_paise: i64,
    pub lower_rate_bps: i32,
    pub upper_rate_bps: i32,
    pub effective_from: OffsetDateTime,
    pub effective_to: Option<OffsetDateTime>,
    pub is_active: bool,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub struct TaxVariantRow {
    pub sku: String,
    pub product_title: String,
    pub price_paise: i64,
    pub is_active: bool,
    pub product_status: String,
    pub category_is_active: bool,
    pub allow_custom_size: bool,
    pub custom_base_price_paise: i64,
}

#[derive(Debug, Clone)]
pub struct TaxCartLineRow {
    pub sku: String,
    pub product_title: String,
    pub quantity: i32,
    pub is_custom_size: bool,
    pub custom_measurements: Option<JsonValue>,
    pub price_paise: i64,
    pub custom_base_price_paise: i64,
}

pub async fn load_settings<'e, E>(exec: E) -> Result<Option<StoreTaxSettingsRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        StoreTaxSettingsRow,
        r#"
        SELECT
            legal_name, gstin, registered_address, seller_state_name,
            seller_state_code, default_hsn_code, invoice_prefix,
            shipping_tax_mode, custom_work_tax_mode, updated_at
        FROM store_tax_settings
        WHERE id = 1
        "#
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_settings_tx(
    tx: &mut Transaction<'_, Postgres>,
    legal_name: &str,
    gstin: Option<&str>,
    registered_address: &str,
    seller_state_name: &str,
    seller_state_code: &str,
    default_hsn_code: &str,
    invoice_prefix: &str,
    shipping_tax_mode: &str,
    custom_work_tax_mode: &str,
    updated_by: Uuid,
) -> Result<StoreTaxSettingsRow, sqlx::Error> {
    sqlx::query_as!(
        StoreTaxSettingsRow,
        r#"
        UPDATE store_tax_settings
        SET legal_name = $1,
            gstin = $2,
            registered_address = $3,
            seller_state_name = $4,
            seller_state_code = $5,
            default_hsn_code = $6,
            invoice_prefix = $7,
            shipping_tax_mode = $8,
            custom_work_tax_mode = $9,
            updated_by = $10,
            updated_at = now()
        WHERE id = 1
        RETURNING
            legal_name, gstin, registered_address, seller_state_name,
            seller_state_code, default_hsn_code, invoice_prefix,
            shipping_tax_mode, custom_work_tax_mode, updated_at
        "#,
        legal_name,
        gstin,
        registered_address,
        seller_state_name,
        seller_state_code,
        default_hsn_code,
        invoice_prefix,
        shipping_tax_mode,
        custom_work_tax_mode,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn list_tax_rules(pool: &PgPool) -> Result<Vec<TaxRuleRow>, sqlx::Error> {
    sqlx::query_as!(
        TaxRuleRow,
        r#"
        SELECT
            id, rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_at
        FROM tax_rates
        ORDER BY is_active DESC, effective_from DESC, rule_code ASC
        "#
    )
    .fetch_all(pool)
    .await
}

pub async fn find_effective_tax_rule<'e, E>(
    exec: E,
    at: OffsetDateTime,
) -> Result<Option<TaxRuleRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        TaxRuleRow,
        r#"
        SELECT
            id, rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_at
        FROM tax_rates
        WHERE is_active = TRUE
          AND effective_from <= $1
          AND (effective_to IS NULL OR effective_to > $1)
        ORDER BY effective_from DESC, created_at DESC
        LIMIT 1
        "#,
        at
    )
    .fetch_optional(exec)
    .await
}

pub async fn find_rule_by_id<'e, E>(
    exec: E,
    rule_id: Uuid,
) -> Result<Option<TaxRuleRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        TaxRuleRow,
        r#"
        SELECT
            id, rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_at
        FROM tax_rates
        WHERE id = $1
        "#,
        rule_id
    )
    .fetch_optional(exec)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_tax_rule_tx(
    tx: &mut Transaction<'_, Postgres>,
    rule_code: &str,
    title: &str,
    hsn_code: &str,
    threshold_taxable_paise: i64,
    lower_rate_bps: i32,
    upper_rate_bps: i32,
    effective_from: OffsetDateTime,
    effective_to: Option<OffsetDateTime>,
    is_active: bool,
    updated_by: Uuid,
) -> Result<TaxRuleRow, sqlx::Error> {
    sqlx::query_as!(
        TaxRuleRow,
        r#"
        INSERT INTO tax_rates (
            rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING
            id, rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_at
        "#,
        rule_code,
        title,
        hsn_code,
        threshold_taxable_paise,
        lower_rate_bps,
        upper_rate_bps,
        effective_from,
        effective_to,
        is_active,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_tax_rule_tx(
    tx: &mut Transaction<'_, Postgres>,
    rule_id: Uuid,
    title: &str,
    hsn_code: &str,
    threshold_taxable_paise: i64,
    lower_rate_bps: i32,
    upper_rate_bps: i32,
    effective_from: OffsetDateTime,
    effective_to: Option<OffsetDateTime>,
    is_active: bool,
    updated_by: Uuid,
) -> Result<TaxRuleRow, sqlx::Error> {
    sqlx::query_as!(
        TaxRuleRow,
        r#"
        UPDATE tax_rates
        SET title = $2,
            hsn_code = $3,
            threshold_taxable_paise = $4,
            lower_rate_bps = $5,
            upper_rate_bps = $6,
            effective_from = $7,
            effective_to = $8,
            is_active = $9,
            updated_by = $10,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, rule_code, title, hsn_code, threshold_taxable_paise,
            lower_rate_bps, upper_rate_bps, effective_from, effective_to,
            is_active, updated_at
        "#,
        rule_id,
        title,
        hsn_code,
        threshold_taxable_paise,
        lower_rate_bps,
        upper_rate_bps,
        effective_from,
        effective_to,
        is_active,
        updated_by
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn load_variant_for_tax(
    pool: &PgPool,
    variant_id: Uuid,
) -> Result<Option<TaxVariantRow>, sqlx::Error> {
    sqlx::query_as!(
        TaxVariantRow,
        r#"
        SELECT
            pv.sku,
            p.title AS product_title,
            pv.price_paise,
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

pub async fn load_cart_tax_lines(
    pool: &PgPool,
    cart_id: Uuid,
) -> Result<Vec<TaxCartLineRow>, sqlx::Error> {
    sqlx::query_as!(
        TaxCartLineRow,
        r#"
        SELECT
            pv.sku,
            p.title AS product_title,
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
            ) AS "custom_base_price_paise!"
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
