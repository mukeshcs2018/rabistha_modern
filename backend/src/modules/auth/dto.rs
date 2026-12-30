use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClientTypeDto {
    Web,
    Mobile,
}

impl ClientTypeDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Mobile => "mobile",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OtpPurposeDto {
    Signup,
    Login,
    PasswordReset,
}

impl OtpPurposeDto {
    #[must_use]
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Signup => "signup",
            Self::Login => "login",
            Self::PasswordReset => "password_reset",
        }
    }
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct OtpRequestPayload {
    #[validate(email(message = "must be a valid email address"))]
    #[validate(length(max = 254, message = "must be at most 254 characters"))]
    pub email: String,
    pub purpose: OtpPurposeDto,
    #[validate(length(min = 1, max = 4096, message = "human verification token is required"))]
    pub turnstile_token: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct SignupPayload {
    #[validate(email(message = "must be a valid email address"))]
    #[validate(length(max = 254, message = "must be at most 254 characters"))]
    pub email: String,
    #[validate(length(min = 8, max = 128, message = "must be between 8 and 128 characters"))]
    pub password: String,
    #[validate(length(min = 1, max = 120, message = "must be between 1 and 120 characters"))]
    pub full_name: String,
    #[validate(length(equal = 6, message = "must be a 6-digit verification code"))]
    pub otp_code: String,
    #[validate(length(min = 1, max = 4096, message = "human verification token is required"))]
    pub turnstile_token: String,
    pub client_type: ClientTypeDto,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct LoginPayload {
    #[validate(email(message = "must be a valid email address"))]
    #[validate(length(max = 254, message = "must be at most 254 characters"))]
    pub email: String,
    #[validate(length(min = 1, max = 128, message = "password is required"))]
    pub password: String,
    #[validate(length(min = 1, max = 4096, message = "human verification token is required"))]
    pub turnstile_token: String,
    pub client_type: ClientTypeDto,
    #[validate(length(equal = 6, message = "must be a 6-digit code"))]
    pub totp_code: Option<String>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct OtpLoginPayload {
    #[validate(email(message = "must be a valid email address"))]
    #[validate(length(max = 254, message = "must be at most 254 characters"))]
    pub email: String,
    #[validate(length(equal = 6, message = "must be a 6-digit verification code"))]
    pub otp_code: String,
    #[validate(length(min = 1, max = 4096, message = "human verification token is required"))]
    pub turnstile_token: String,
    pub client_type: ClientTypeDto,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct PasswordResetConfirmPayload {
    #[validate(email(message = "must be a valid email address"))]
    #[validate(length(max = 254, message = "must be at most 254 characters"))]
    pub email: String,
    #[validate(length(equal = 6, message = "must be a 6-digit verification code"))]
    pub otp_code: String,
    #[validate(length(min = 8, max = 128, message = "must be between 8 and 128 characters"))]
    pub new_password: String,
    #[validate(length(min = 1, max = 4096, message = "human verification token is required"))]
    pub turnstile_token: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GenericMessageResponse {
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuthUserDto {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub email_verified: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AuthResponse {
    pub user: AuthUserDto,
    /// Populated only for `client_type = "mobile"`. Web clients receive an HttpOnly session cookie.
    pub session_token: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MeResponse {
    pub user: AuthUserDto,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct RevokeSessionsPayload {
    #[serde(default)]
    pub include_current: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RevokeSessionsResponse {
    pub message: String,
    pub revoked_count: u64,
}
