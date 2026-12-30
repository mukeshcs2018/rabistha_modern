use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ipnet::IpNet;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        admin::{
            dto::{
                AdminUserDetailResponse, AdminUserSummaryDto, AdminUsersListResponse,
                AuditLogEntryDto, AuditLogsListResponse, BlockUserPayload, ListAdminUsersQuery,
                ListAuditLogsQuery, SetUserRolesPayload,
            },
            repo,
        },
        auth::repo as auth_repo,
    },
    state::AppState,
};

pub const DEFAULT_PAGE_LIMIT: i64 = 20;
pub const MAX_PAGE_LIMIT: i64 = 100;

fn parse_limit(raw: Option<i64>) -> Result<i64, AppError> {
    let limit = raw.unwrap_or(DEFAULT_PAGE_LIMIT);
    if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_PAGE_LIMIT}."
        )));
    }
    Ok(limit)
}

#[must_use]
pub fn encode_cursor(ts: OffsetDateTime, id: Uuid) -> String {
    let payload = format!("{}:{id}", ts.unix_timestamp_nanos());
    URL_SAFE_NO_PAD.encode(payload.as_bytes())
}

pub fn decode_cursor(raw: &str) -> Result<(OffsetDateTime, Uuid), AppError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(raw.trim().as_bytes())
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let (ts_part, id_part) = text
        .split_once(':')
        .ok_or_else(|| AppError::bad_request("Invalid pagination cursor."))?;
    let nanos: i128 = ts_part
        .parse()
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let ts = OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    let id = Uuid::parse_str(id_part)
        .map_err(|_| AppError::bad_request("Invalid pagination cursor."))?;
    Ok((ts, id))
}

fn map_user_row(row: repo::AdminUserRow, roles: Vec<String>) -> AdminUserSummaryDto {
    AdminUserSummaryDto {
        id: row.id,
        email: row.email,
        full_name: row.full_name,
        is_active: row.is_active,
        blocked_at: row.blocked_at,
        blocked_reason: row.blocked_reason,
        totp_enabled: row.totp_enabled,
        email_verified_at: row.email_verified_at,
        created_at: row.created_at,
        roles,
    }
}

pub async fn list_users(
    state: &AppState,
    query: ListAdminUsersQuery,
) -> Result<AdminUsersListResponse, AppError> {
    let limit = parse_limit(query.limit)?;
    let cursor = query.cursor.as_deref().map(decode_cursor).transpose()?;
    let search_lower = query
        .q
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    if let Some(ref search) = search_lower
        && search.chars().count() > 100
    {
        return Err(AppError::bad_request(
            "Search query must be at most 100 characters.",
        ));
    }

    let mut rows = repo::list_users_cursor(
        &state.db,
        cursor,
        limit + 1,
        query.role.map(|r| r.as_db_str()),
        query.is_blocked,
        search_lower.as_deref(),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to list admin users");
        AppError::Internal
    })?;

    let limit_usize = usize::try_from(limit).unwrap_or(20);
    let has_more = rows.len() > limit_usize;
    if has_more {
        rows.truncate(limit_usize);
    }

    let next_cursor = if has_more {
        rows.last()
            .map(|last| encode_cursor(last.created_at, last.id))
    } else {
        None
    };

    let user_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut roles_by_user = repo::fetch_roles_for_users(&state.db, &user_ids)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to fetch roles for admin user list");
            AppError::Internal
        })?;

    let users = rows
        .into_iter()
        .map(|row| {
            let roles = roles_by_user.remove(&row.id).unwrap_or_default();
            map_user_row(row, roles)
        })
        .collect();

    Ok(AdminUsersListResponse { users, next_cursor })
}

pub async fn get_user_detail(
    state: &AppState,
    user_id: Uuid,
) -> Result<AdminUserDetailResponse, AppError> {
    let Some(row) = repo::find_admin_user_by_id(&state.db, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to fetch admin user detail");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("User not found."));
    };

    let roles = auth_repo::list_user_roles(&state.db, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load roles for user detail");
            AppError::Internal
        })?;
    let active_sessions_count = repo::count_active_sessions(&state.db, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to count active sessions for user");
            AppError::Internal
        })?;

    Ok(AdminUserDetailResponse {
        user: map_user_row(row, roles),
        active_sessions_count,
    })
}

pub async fn block_user(
    state: &AppState,
    actor_id: Uuid,
    target_id: Uuid,
    payload: BlockUserPayload,
    meta: RequestMeta,
) -> Result<AdminUserDetailResponse, AppError> {
    if actor_id == target_id {
        return Err(AppError::bad_request("You cannot block your own account."));
    }

    let reason = payload.reason.trim().to_owned();
    if reason.len() < 3 || reason.chars().count() > 250 {
        let mut fields = ErrorFields::new();
        fields.insert(
            "reason".to_owned(),
            vec!["must be between 3 and 250 characters".to_owned()],
        );
        return Err(AppError::validation("Validation failed.", fields));
    }

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start block_user tx");
        AppError::Internal
    })?;

    let Some(_existing) = repo::lock_user_for_admin_update(&mut tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock target user for block");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("User not found."));
    };

    let roles = auth_repo::list_user_roles(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load target roles in block_user");
            AppError::Internal
        })?;

    if roles.iter().any(|r| r == "admin") {
        let other_admins = repo::count_other_active_admins(&mut tx, target_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to count active admins");
                AppError::Internal
            })?;
        if other_admins == 0 {
            return Err(AppError::bad_request(
                "Cannot block the last active admin account.",
            ));
        }
    }

    let Some(updated) = repo::set_user_blocked(&mut tx, target_id, &reason)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to set user blocked");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("User not found."));
    };

    let revoked_sessions = auth_repo::delete_all_user_sessions(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to revoke sessions when blocking user");
            AppError::Internal
        })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.user_blocked",
        "user",
        Some(&target_id.to_string()),
        json!({
            "reason": reason,
            "revoked_sessions": revoked_sessions,
        }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write admin.user_blocked audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit block_user tx");
        AppError::Internal
    })?;

    Ok(AdminUserDetailResponse {
        user: map_user_row(updated, roles),
        active_sessions_count: 0,
    })
}

pub async fn unblock_user(
    state: &AppState,
    actor_id: Uuid,
    target_id: Uuid,
    meta: RequestMeta,
) -> Result<AdminUserDetailResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start unblock_user tx");
        AppError::Internal
    })?;

    let Some(updated) = repo::clear_user_blocked(&mut tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to unblock user");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("User not found."));
    };

    let roles = auth_repo::list_user_roles(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list roles in unblock_user");
            AppError::Internal
        })?;

    let active_sessions_count = repo::count_active_sessions(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to count active sessions in unblock_user");
            AppError::Internal
        })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.user_unblocked",
        "user",
        Some(&target_id.to_string()),
        json!({}),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write admin.user_unblocked audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit unblock_user tx");
        AppError::Internal
    })?;

    Ok(AdminUserDetailResponse {
        user: map_user_row(updated, roles),
        active_sessions_count,
    })
}

pub async fn set_user_roles(
    state: &AppState,
    actor_id: Uuid,
    target_id: Uuid,
    payload: SetUserRolesPayload,
    meta: RequestMeta,
) -> Result<AdminUserDetailResponse, AppError> {
    let mut unique_roles: Vec<&'static str> = Vec::new();
    for role in payload.roles {
        let name = role.as_db_str();
        if !unique_roles.contains(&name) {
            unique_roles.push(name);
        }
    }
    unique_roles.sort_unstable();

    if unique_roles.is_empty() {
        let mut fields = ErrorFields::new();
        fields.insert(
            "roles".to_owned(),
            vec!["at least one role must be assigned".to_owned()],
        );
        return Err(AppError::validation("Validation failed.", fields));
    }

    let wants_admin = unique_roles.contains(&"admin");

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin set_user_roles tx");
        AppError::Internal
    })?;

    let Some(target) = repo::lock_user_for_admin_update(&mut tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock user in set_user_roles");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("User not found."));
    };

    let previous_roles = auth_repo::list_user_roles(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to fetch previous roles");
            AppError::Internal
        })?;
    let was_admin = previous_roles.iter().any(|r| r == "admin");

    if wants_admin && !target.totp_enabled {
        return Err(AppError::bad_request(
            "Admin accounts require enrolled TOTP two-factor authentication via the CLI.",
        ));
    }

    if was_admin && !wants_admin {
        if actor_id == target_id {
            return Err(AppError::bad_request(
                "You cannot remove your own admin role.",
            ));
        }
        let other_admins = repo::count_other_active_admins(&mut tx, target_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to count active admins in set_user_roles");
                AppError::Internal
            })?;
        if other_admins == 0 {
            return Err(AppError::bad_request(
                "At least one active admin account must remain.",
            ));
        }
    }

    repo::replace_user_roles(&mut tx, target_id, &unique_roles, actor_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to replace user roles");
            AppError::Internal
        })?;

    let next_roles: Vec<String> = unique_roles.iter().map(|s| (*s).to_owned()).collect();
    let active_sessions_count = repo::count_active_sessions(&mut *tx, target_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to count sessions in set_user_roles");
            AppError::Internal
        })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.user_roles_updated",
        "user",
        Some(&target_id.to_string()),
        json!({
            "previous_roles": previous_roles,
            "roles": next_roles,
        }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write admin.user_roles_updated audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit set_user_roles tx");
        AppError::Internal
    })?;

    Ok(AdminUserDetailResponse {
        user: map_user_row(target, next_roles),
        active_sessions_count,
    })
}

pub async fn list_audit_logs(
    state: &AppState,
    query: ListAuditLogsQuery,
) -> Result<AuditLogsListResponse, AppError> {
    let limit = parse_limit(query.limit)?;
    let cursor = query.cursor.as_deref().map(decode_cursor).transpose()?;
    let action_filter = query
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(action) = action_filter
        && (action.len() > 80
            || !action
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
    {
        return Err(AppError::bad_request("Invalid action filter."));
    }

    let mut rows = repo::list_audit_logs_cursor(
        &state.db,
        cursor,
        limit + 1,
        action_filter,
        query.actor_user_id,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to list audit logs");
        AppError::Internal
    })?;

    let limit_usize = usize::try_from(limit).unwrap_or(20);
    let has_more = rows.len() > limit_usize;
    if has_more {
        rows.truncate(limit_usize);
    }

    let next_cursor = if has_more {
        rows.last()
            .map(|last| encode_cursor(last.created_at, last.id))
    } else {
        None
    };

    let entries = rows
        .into_iter()
        .map(|row| AuditLogEntryDto {
            id: row.id,
            actor_user_id: row.actor_user_id,
            actor_email: row.actor_email,
            actor_ip: row.actor_ip,
            request_id: row.request_id,
            action: row.action,
            resource_type: row.resource_type,
            resource_id: row.resource_id,
            metadata: row.metadata,
            created_at: row.created_at,
        })
        .collect();

    Ok(AuditLogsListResponse {
        entries,
        next_cursor,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_cursor_and_rejects_malformed() {
        let now = OffsetDateTime::now_utc();
        let id = Uuid::new_v4();
        let encoded = encode_cursor(now, id);
        let (dec_ts, dec_id) = decode_cursor(&encoded).unwrap();
        assert_eq!(dec_id, id);
        assert_eq!(dec_ts.unix_timestamp_nanos(), now.unix_timestamp_nanos());

        assert!(decode_cursor("!!!invalid!!!").is_err());
        assert!(decode_cursor("bm9fY29sb24").is_err());
    }
}
