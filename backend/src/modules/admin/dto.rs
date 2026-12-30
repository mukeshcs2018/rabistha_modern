use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoleNameDto {
    Customer,
    Staff,
    Admin,
}

impl RoleNameDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Staff => "staff",
            Self::Admin => "admin",
        }
    }
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAdminUsersQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub role: Option<RoleNameDto>,
    pub is_blocked: Option<bool>,
    pub q: Option<String>,
}

#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAuditLogsQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
    pub action: Option<String>,
    pub actor_user_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminUserSummaryDto {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub is_active: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    pub blocked_at: Option<OffsetDateTime>,
    pub blocked_reason: Option<String>,
    pub totp_enabled: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    pub email_verified_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminUsersListResponse {
    pub users: Vec<AdminUserSummaryDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminUserDetailResponse {
    pub user: AdminUserSummaryDto,
    pub active_sessions_count: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BlockUserPayload {
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetUserRolesPayload {
    pub roles: Vec<RoleNameDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuditLogEntryDto {
    pub id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub actor_email: Option<String>,
    pub actor_ip: Option<String>,
    pub request_id: Option<String>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub metadata: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuditLogsListResponse {
    pub entries: Vec<AuditLogEntryDto>,
    pub next_cursor: Option<String>,
}
