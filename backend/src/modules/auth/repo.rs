use ipnet::IpNet;
use serde_json::Value;
use sqlx::{PgExecutor, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub password_hash: Option<String>,
    pub full_name: String,
    pub is_active: bool,
    pub blocked_at: Option<OffsetDateTime>,
    pub totp_secret_encrypted: Option<Vec<u8>>,
    pub totp_enabled: bool,
    pub email_verified_at: Option<OffsetDateTime>,
}

#[derive(Debug)]
pub struct OtpRow {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub code_hash: Vec<u8>,
    pub attempts: i16,
    pub max_attempts: i16,
}

#[derive(Debug)]
pub struct SessionAuthRow {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub client_type: String,
    pub idle_expires_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub email: String,
    pub full_name: String,
    pub is_active: bool,
    pub blocked_at: Option<OffsetDateTime>,
    pub email_verified_at: Option<OffsetDateTime>,
}

pub async fn find_user_by_email<'e, E>(
    exec: E,
    email_lower: &str,
) -> Result<Option<UserRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        UserRow,
        r#"
        SELECT
            id,
            email,
            password_hash,
            full_name,
            is_active,
            blocked_at,
            totp_secret_encrypted,
            totp_enabled,
            email_verified_at
        FROM users
        WHERE LOWER(email) = $1
        "#,
        email_lower
    )
    .fetch_optional(exec)
    .await
}

pub async fn insert_customer_user(
    tx: &mut Transaction<'_, Postgres>,
    email_lower: &str,
    password_hash: &str,
    full_name: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO users (email, password_hash, full_name, email_verified_at)
        VALUES ($1, $2, $3, now())
        RETURNING id
        "#,
        email_lower,
        password_hash,
        full_name
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn assign_role_by_name(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    role_name: &str,
    assigned_by: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO user_roles (user_id, role_id, assigned_by)
        SELECT $1, r.id, $3
        FROM roles r
        WHERE r.name = $2
        ON CONFLICT (user_id, role_id) DO NOTHING
        "#,
        user_id,
        role_name,
        assigned_by
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn list_user_roles<'e, E>(exec: E, user_id: Uuid) -> Result<Vec<String>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        SELECT r.name
        FROM user_roles ur
        JOIN roles r ON r.id = ur.role_id
        WHERE ur.user_id = $1
        ORDER BY r.name ASC
        "#,
        user_id
    )
    .fetch_all(exec)
    .await
}

pub async fn list_user_permissions<'e, E>(
    exec: E,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_scalar!(
        r#"
        SELECT DISTINCT p.code
        FROM user_roles ur
        JOIN role_permissions rp ON rp.role_id = ur.role_id
        JOIN permissions p ON p.id = rp.permission_id
        WHERE ur.user_id = $1
        ORDER BY p.code ASC
        "#,
        user_id
    )
    .fetch_all(exec)
    .await
}

pub async fn latest_otp_created_at(
    tx: &mut Transaction<'_, Postgres>,
    email_lower: &str,
    purpose: &str,
) -> Result<Option<OffsetDateTime>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT created_at
        FROM otp_codes
        WHERE email = $1 AND purpose = $2
        ORDER BY created_at DESC
        LIMIT 1
        "#,
        email_lower,
        purpose
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn count_recent_otps_for_email(
    tx: &mut Transaction<'_, Postgres>,
    email_lower: &str,
    since: OffsetDateTime,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM otp_codes
        WHERE email = $1 AND created_at >= $2
        "#,
        email_lower,
        since
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

pub async fn count_recent_otps_for_ip(
    tx: &mut Transaction<'_, Postgres>,
    ip: IpNet,
    since: OffsetDateTime,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM otp_codes
        WHERE request_ip = $1 AND created_at >= $2
        "#,
        ip,
        since
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

pub async fn insert_otp_code(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Option<Uuid>,
    email_lower: &str,
    purpose: &str,
    code_hash: &[u8],
    request_ip: Option<IpNet>,
    expires_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO otp_codes (user_id, email, purpose, code_hash, request_ip, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
        user_id,
        email_lower,
        purpose,
        code_hash,
        request_ip,
        expires_at
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn lock_latest_active_otp(
    tx: &mut Transaction<'_, Postgres>,
    email_lower: &str,
    purpose: &str,
    now: OffsetDateTime,
) -> Result<Option<OtpRow>, sqlx::Error> {
    sqlx::query_as!(
        OtpRow,
        r#"
        SELECT id, user_id, code_hash, attempts, max_attempts
        FROM otp_codes
        WHERE email = $1
          AND purpose = $2
          AND consumed_at IS NULL
          AND expires_at > $3
        ORDER BY created_at DESC
        LIMIT 1
        FOR UPDATE
        "#,
        email_lower,
        purpose,
        now
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn increment_otp_attempts(
    tx: &mut Transaction<'_, Postgres>,
    otp_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE otp_codes
        SET attempts = attempts + 1
        WHERE id = $1 AND attempts < max_attempts
        "#,
        otp_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn mark_otp_consumed(
    tx: &mut Transaction<'_, Postgres>,
    otp_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE otp_codes
        SET consumed_at = now()
        WHERE id = $1 AND consumed_at IS NULL
        "#,
        otp_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_session(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    token_hash: &[u8],
    client_type: &str,
    user_agent: Option<&str>,
    ip_address: Option<IpNet>,
    idle_expires_at: OffsetDateTime,
    expires_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO sessions (
            user_id, token_hash, client_type, user_agent, ip_address, idle_expires_at, expires_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id
        "#,
        user_id,
        token_hash,
        client_type,
        user_agent,
        ip_address,
        idle_expires_at,
        expires_at
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn find_session_with_user<'e, E>(
    exec: E,
    token_hash: &[u8],
) -> Result<Option<SessionAuthRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        SessionAuthRow,
        r#"
        SELECT
            s.id AS session_id,
            s.user_id,
            s.client_type,
            s.idle_expires_at,
            s.expires_at,
            u.email,
            u.full_name,
            u.is_active,
            u.blocked_at,
            u.email_verified_at
        FROM sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.token_hash = $1
        "#,
        token_hash
    )
    .fetch_optional(exec)
    .await
}

pub async fn touch_session<'e, E>(
    exec: E,
    session_id: Uuid,
    new_idle_expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        UPDATE sessions
        SET last_seen_at = now(),
            idle_expires_at = $2
        WHERE id = $1
        "#,
        session_id,
        new_idle_expires_at
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn delete_session_by_hash<'e, E>(exec: E, token_hash: &[u8]) -> Result<u64, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let res = sqlx::query!(
        r#"
        DELETE FROM sessions
        WHERE token_hash = $1
        "#,
        token_hash
    )
    .execute(exec)
    .await?;
    Ok(res.rows_affected())
}

pub async fn delete_all_user_sessions<'e, E>(exec: E, user_id: Uuid) -> Result<u64, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let res = sqlx::query!(
        r#"
        DELETE FROM sessions
        WHERE user_id = $1
        "#,
        user_id
    )
    .execute(exec)
    .await?;
    Ok(res.rows_affected())
}

pub async fn delete_other_user_sessions<'e, E>(
    exec: E,
    user_id: Uuid,
    keep_session_id: Uuid,
) -> Result<u64, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let res = sqlx::query!(
        r#"
        DELETE FROM sessions
        WHERE user_id = $1 AND id <> $2
        "#,
        user_id,
        keep_session_id
    )
    .execute(exec)
    .await?;
    Ok(res.rows_affected())
}

pub async fn update_user_password(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    password_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET password_hash = $2,
            updated_at = now()
        WHERE id = $1
        "#,
        user_id,
        password_hash
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn mark_user_email_verified(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET email_verified_at = COALESCE(email_verified_at, now()),
            updated_at = now()
        WHERE id = $1
        "#,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn upsert_admin_user(
    tx: &mut Transaction<'_, Postgres>,
    email_lower: &str,
    password_hash: &str,
    full_name: &str,
    totp_secret_encrypted: &[u8],
) -> Result<Uuid, sqlx::Error> {
    if let Some(existing) = find_user_by_email(&mut **tx, email_lower).await? {
        sqlx::query!(
            r#"
            UPDATE users
            SET password_hash = $2,
                full_name = CASE WHEN $3 = '' THEN full_name ELSE $3 END,
                totp_secret_encrypted = $4,
                totp_enabled = TRUE,
                is_active = TRUE,
                blocked_at = NULL,
                blocked_reason = NULL,
                email_verified_at = COALESCE(email_verified_at, now()),
                updated_at = now()
            WHERE id = $1
            "#,
            existing.id,
            password_hash,
            full_name,
            totp_secret_encrypted
        )
        .execute(&mut **tx)
        .await?;
        Ok(existing.id)
    } else {
        sqlx::query_scalar!(
            r#"
            INSERT INTO users (
                email, password_hash, full_name, is_active, totp_secret_encrypted, totp_enabled, email_verified_at
            )
            VALUES ($1, $2, $3, TRUE, $4, TRUE, now())
            RETURNING id
            "#,
            email_lower,
            password_hash,
            full_name,
            totp_secret_encrypted
        )
        .fetch_one(&mut **tx)
        .await
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_audit_log<'e, E>(
    exec: E,
    actor_user_id: Option<Uuid>,
    actor_ip: Option<IpNet>,
    request_id: Option<&str>,
    action: &str,
    resource_type: &str,
    resource_id: Option<&str>,
    metadata: Value,
) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query!(
        r#"
        INSERT INTO audit_log (
            actor_user_id, actor_ip, request_id, action, resource_type, resource_id, metadata
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
        actor_user_id,
        actor_ip,
        request_id,
        action,
        resource_type,
        resource_id,
        metadata
    )
    .execute(exec)
    .await?;
    Ok(())
}
