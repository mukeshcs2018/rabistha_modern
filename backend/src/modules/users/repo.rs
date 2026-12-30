use sqlx::{PgExecutor, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug)]
pub struct AddressRow {
    pub id: Uuid,
    pub label: String,
    pub recipient_name: String,
    pub phone: String,
    pub line1: String,
    pub line2: Option<String>,
    pub landmark: Option<String>,
    pub city: String,
    pub state: String,
    pub pincode: String,
    pub country: String,
    pub is_default: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub async fn update_user_full_name<'e, E>(
    exec: E,
    user_id: Uuid,
    full_name: &str,
) -> Result<bool, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let res = sqlx::query!(
        r#"
        UPDATE users
        SET full_name = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        user_id,
        full_name
    )
    .execute(exec)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn list_addresses_for_user<'e, E>(
    exec: E,
    user_id: Uuid,
) -> Result<Vec<AddressRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        AddressRow,
        r#"
        SELECT
            id, label, recipient_name, phone, line1, line2, landmark,
            city, state, pincode, country, is_default, created_at, updated_at
        FROM addresses
        WHERE user_id = $1
        ORDER BY is_default DESC, created_at DESC, id DESC
        "#,
        user_id
    )
    .fetch_all(exec)
    .await
}

pub async fn count_addresses_for_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM addresses
        WHERE user_id = $1
        "#,
        user_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

pub async fn lock_address_for_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    address_id: Uuid,
) -> Result<Option<AddressRow>, sqlx::Error> {
    sqlx::query_as!(
        AddressRow,
        r#"
        SELECT
            id, label, recipient_name, phone, line1, line2, landmark,
            city, state, pincode, country, is_default, created_at, updated_at
        FROM addresses
        WHERE id = $1 AND user_id = $2
        FOR UPDATE
        "#,
        address_id,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn clear_default_addresses(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE addresses
        SET is_default = FALSE,
            updated_at = now()
        WHERE user_id = $1 AND is_default = TRUE
        "#,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_address(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    label: &str,
    recipient_name: &str,
    phone: &str,
    line1: &str,
    line2: Option<&str>,
    landmark: Option<&str>,
    city: &str,
    state: &str,
    pincode: &str,
    is_default: bool,
) -> Result<AddressRow, sqlx::Error> {
    sqlx::query_as!(
        AddressRow,
        r#"
        INSERT INTO addresses (
            user_id, label, recipient_name, phone, line1, line2, landmark,
            city, state, pincode, country, is_default
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'IN', $11)
        RETURNING
            id, label, recipient_name, phone, line1, line2, landmark,
            city, state, pincode, country, is_default, created_at, updated_at
        "#,
        user_id,
        label,
        recipient_name,
        phone,
        line1,
        line2,
        landmark,
        city,
        state,
        pincode,
        is_default
    )
    .fetch_one(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_address_for_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    address_id: Uuid,
    label: &str,
    recipient_name: &str,
    phone: &str,
    line1: &str,
    line2: Option<&str>,
    landmark: Option<&str>,
    city: &str,
    state: &str,
    pincode: &str,
    is_default: bool,
) -> Result<Option<AddressRow>, sqlx::Error> {
    sqlx::query_as!(
        AddressRow,
        r#"
        UPDATE addresses
        SET label = $3,
            recipient_name = $4,
            phone = $5,
            line1 = $6,
            line2 = $7,
            landmark = $8,
            city = $9,
            state = $10,
            pincode = $11,
            is_default = $12,
            updated_at = now()
        WHERE id = $1 AND user_id = $2
        RETURNING
            id, label, recipient_name, phone, line1, line2, landmark,
            city, state, pincode, country, is_default, created_at, updated_at
        "#,
        address_id,
        user_id,
        label,
        recipient_name,
        phone,
        line1,
        line2,
        landmark,
        city,
        state,
        pincode,
        is_default
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn delete_address_for_user(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    address_id: Uuid,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        DELETE FROM addresses
        WHERE id = $1 AND user_id = $2
        RETURNING is_default
        "#,
        address_id,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn promote_latest_address_as_default(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE addresses
        SET is_default = TRUE,
            updated_at = now()
        WHERE id = (
            SELECT id
            FROM addresses
            WHERE user_id = $1
            ORDER BY created_at DESC, id DESC
            LIMIT 1
        )
        "#,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
