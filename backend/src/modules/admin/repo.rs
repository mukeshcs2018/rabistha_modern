use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::{PgExecutor, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug)]
pub struct AdminUserRow {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub is_active: bool,
    pub blocked_at: Option<OffsetDateTime>,
    pub blocked_reason: Option<String>,
    pub totp_enabled: bool,
    pub email_verified_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug)]
pub struct AuditLogRow {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub actor_email: Option<String>,
    pub actor_ip: Option<String>,
    pub request_id: Option<String>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub metadata: Value,
    pub created_at: OffsetDateTime,
}

pub async fn list_users_cursor<'e, E>(
    exec: E,
    cursor: Option<(OffsetDateTime, Uuid)>,
    limit_plus_one: i64,
    role_filter: Option<&str>,
    is_blocked: Option<bool>,
    search_lower: Option<&str>,
) -> Result<Vec<AdminUserRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let cursor_ts = cursor.map(|(ts, _)| ts);
    let cursor_id = cursor.map(|(_, id)| id);

    sqlx::query_as!(
        AdminUserRow,
        r#"
        SELECT
            u.id,
            u.email,
            u.full_name,
            u.is_active,
            u.blocked_at,
            u.blocked_reason,
            u.totp_enabled,
            u.email_verified_at,
            u.created_at
        FROM users u
        WHERE (
                $1::timestamptz IS NULL
                OR (u.created_at, u.id) < ($1, $2)
            )
            AND (
                $3::text IS NULL
                OR EXISTS (
                    SELECT 1
                    FROM user_roles ur
                    JOIN roles r ON r.id = ur.role_id
                    WHERE ur.user_id = u.id AND r.name = $3
                )
            )
            AND (
                $4::boolean IS NULL
                OR ($4 = TRUE AND u.blocked_at IS NOT NULL)
                OR ($4 = FALSE AND u.blocked_at IS NULL)
            )
            AND (
                $5::text IS NULL
                OR STRPOS(LOWER(u.email), $5) > 0
                OR STRPOS(LOWER(u.full_name), $5) > 0
            )
        ORDER BY u.created_at DESC, u.id DESC
        LIMIT $6
        "#,
        cursor_ts,
        cursor_id,
        role_filter,
        is_blocked,
        search_lower,
        limit_plus_one
    )
    .fetch_all(exec)
    .await
}

pub async fn fetch_roles_for_users<'e, E>(
    exec: E,
    user_ids: &[Uuid],
) -> Result<BTreeMap<Uuid, Vec<String>>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    if user_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT ur.user_id, r.name
        FROM user_roles ur
        JOIN roles r ON r.id = ur.role_id
        WHERE ur.user_id = ANY($1)
        ORDER BY r.name ASC
        "#,
        user_ids
    )
    .fetch_all(exec)
    .await?;

    let mut grouped: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    for row in rows {
        grouped.entry(row.user_id).or_default().push(row.name);
    }
    Ok(grouped)
}

pub async fn find_admin_user_by_id<'e, E>(
    exec: E,
    user_id: Uuid,
) -> Result<Option<AdminUserRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    sqlx::query_as!(
        AdminUserRow,
        r#"
        SELECT
            id,
            email,
            full_name,
            is_active,
            blocked_at,
            blocked_reason,
            totp_enabled,
            email_verified_at,
            created_at
        FROM users
        WHERE id = $1
        "#,
        user_id
    )
    .fetch_optional(exec)
    .await
}

pub async fn lock_user_for_admin_update(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<Option<AdminUserRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminUserRow,
        r#"
        SELECT
            id,
            email,
            full_name,
            is_active,
            blocked_at,
            blocked_reason,
            totp_enabled,
            email_verified_at,
            created_at
        FROM users
        WHERE id = $1
        FOR UPDATE
        "#,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn count_active_sessions<'e, E>(exec: E, user_id: Uuid) -> Result<i64, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*)
        FROM sessions
        WHERE user_id = $1 AND expires_at > now() AND idle_expires_at > now()
        "#,
        user_id
    )
    .fetch_one(exec)
    .await?;
    Ok(count.unwrap_or(0))
}

pub async fn count_other_active_admins(
    tx: &mut Transaction<'_, Postgres>,
    excluded_user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(DISTINCT u.id)
        FROM users u
        JOIN user_roles ur ON ur.user_id = u.id
        JOIN roles r ON r.id = ur.role_id
        WHERE r.name = 'admin'
          AND u.id <> $1
          AND u.is_active = TRUE
          AND u.blocked_at IS NULL
        "#,
        excluded_user_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

pub async fn set_user_blocked(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    reason: &str,
) -> Result<Option<AdminUserRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminUserRow,
        r#"
        UPDATE users
        SET blocked_at = now(),
            blocked_reason = $2,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, email, full_name, is_active, blocked_at, blocked_reason,
            totp_enabled, email_verified_at, created_at
        "#,
        user_id,
        reason
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn clear_user_blocked(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<Option<AdminUserRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminUserRow,
        r#"
        UPDATE users
        SET blocked_at = NULL,
            blocked_reason = NULL,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id, email, full_name, is_active, blocked_at, blocked_reason,
            totp_enabled, email_verified_at, created_at
        "#,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await
}

pub async fn replace_user_roles(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    role_names: &[&str],
    assigned_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM user_roles
        WHERE user_id = $1
        "#,
        user_id
    )
    .execute(&mut **tx)
    .await?;

    let role_list: Vec<String> = role_names.iter().map(|s| (*s).to_owned()).collect();
    sqlx::query!(
        r#"
        INSERT INTO user_roles (user_id, role_id, assigned_by)
        SELECT $1, r.id, $3
        FROM roles r
        WHERE r.name = ANY($2)
        "#,
        user_id,
        &role_list,
        assigned_by
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn list_audit_logs_cursor<'e, E>(
    exec: E,
    cursor: Option<(OffsetDateTime, Uuid)>,
    limit_plus_one: i64,
    action_filter: Option<&str>,
    actor_user_id: Option<Uuid>,
) -> Result<Vec<AuditLogRow>, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let cursor_ts = cursor.map(|(ts, _)| ts);
    let cursor_id = cursor.map(|(_, id)| id);

    sqlx::query_as!(
        AuditLogRow,
        r#"
        SELECT
            a.id,
            a.actor_user_id,
            u.email AS "actor_email?",
            a.actor_ip::TEXT AS "actor_ip?",
            a.request_id,
            a.action,
            a.resource_type,
            a.resource_id,
            a.metadata,
            a.created_at
        FROM audit_log a
        LEFT JOIN users u ON u.id = a.actor_user_id
        WHERE (
                $1::timestamptz IS NULL
                OR (a.created_at, a.id) < ($1, $2)
            )
            AND ($3::text IS NULL OR a.action = $3)
            AND ($4::uuid IS NULL OR a.actor_user_id = $4)
        ORDER BY a.created_at DESC, a.id DESC
        LIMIT $5
        "#,
        cursor_ts,
        cursor_id,
        action_filter,
        actor_user_id,
        limit_plus_one
    )
    .fetch_all(exec)
    .await
}
