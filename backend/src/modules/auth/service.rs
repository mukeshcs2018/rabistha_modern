use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ipnet::IpNet;
use serde_json::json;
use sha2::{Digest, Sha256};
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    error::AppError,
    extract::validate_dto,
    middleware::RequestMeta,
    modules::auth::{
        dto::{
            AuthResponse, AuthUserDto, ClientTypeDto, GenericMessageResponse, LoginPayload,
            OtpLoginPayload, OtpPurposeDto, OtpRequestPayload, PasswordResetConfirmPayload,
            RevokeSessionsResponse, SignupPayload,
        },
        email::EmailMessage,
        otp::{
            OTP_DAILY_CAP_PER_EMAIL, OTP_DAILY_CAP_PER_IP, OTP_EXPIRY_MINUTES,
            OTP_RESEND_COOLDOWN_SECONDS, OtpService,
        },
        password::{PasswordService, validate_password_strength},
        repo,
        totp::TotpService,
    },
    state::AppState,
};

#[derive(Debug)]
pub struct CreatedSession {
    pub raw_token: String,
    pub response: AuthResponse,
}

#[derive(Debug)]
pub struct CreatedAdminInfo {
    pub user_id: Uuid,
    pub email: String,
    pub otpauth_url: String,
    pub base32_secret: zeroize::Zeroizing<String>,
}

#[must_use]
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

pub fn generate_session_token() -> Result<(String, [u8; 32]), AppError> {
    let mut raw = [0_u8; 32];
    getrandom::fill(&mut raw).map_err(|err| {
        tracing::error!(error = %err, "failed to read OS random bytes for session token");
        AppError::Internal
    })?;
    let token = URL_SAFE_NO_PAD.encode(raw);
    let hash = hash_session_token(&token);
    Ok((token, hash))
}

#[must_use]
pub fn hash_session_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

pub async fn request_otp(
    state: &AppState,
    payload: OtpRequestPayload,
    meta: RequestMeta,
) -> Result<GenericMessageResponse, AppError> {
    validate_dto(&payload)?;
    state
        .turnstile
        .verify(&payload.turnstile_token, meta.client_ip)
        .await?;

    let email = normalize_email(&payload.email);
    let purpose = payload.purpose.as_db_str();
    let now = OffsetDateTime::now_utc();
    let day_ago = now - TimeDuration::hours(24);
    let ip_net = meta.client_ip.map(IpNet::from);

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start otp_request tx");
        AppError::Internal
    })?;

    if let Some(ip) = ip_net {
        let ip_count = repo::count_recent_otps_for_ip(&mut tx, ip, day_ago)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to check IP OTP daily cap");
                AppError::Internal
            })?;
        if ip_count >= OTP_DAILY_CAP_PER_IP {
            return Err(AppError::rate_limited(
                "Too many verification code requests. Please try again later.",
                3600,
            ));
        }
    }

    if let Some(last_created) = repo::latest_otp_created_at(&mut tx, &email, purpose)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to check OTP resend cooldown");
            AppError::Internal
        })?
    {
        let elapsed = (now - last_created).whole_seconds();
        if elapsed < OTP_RESEND_COOLDOWN_SECONDS {
            let remaining = u64::try_from(OTP_RESEND_COOLDOWN_SECONDS - elapsed).unwrap_or(60);
            return Err(AppError::rate_limited(
                "Please wait before requesting another verification code.",
                remaining.max(1),
            ));
        }
    }

    let email_count = repo::count_recent_otps_for_email(&mut tx, &email, day_ago)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to check email OTP daily cap");
            AppError::Internal
        })?;
    if email_count >= OTP_DAILY_CAP_PER_EMAIL {
        return Err(AppError::rate_limited(
            "Daily verification code limit reached. Please try again later.",
            3600,
        ));
    }

    let existing_user = repo::find_user_by_email(&mut *tx, &email)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to check user eligibility for OTP");
            AppError::Internal
        })?;

    let should_deliver = match (payload.purpose, &existing_user) {
        (OtpPurposeDto::Signup, None) => true,
        (OtpPurposeDto::Signup, Some(_)) => false,
        (OtpPurposeDto::Login, Some(user)) => {
            if !user.is_active || user.blocked_at.is_some() || user.totp_enabled {
                false
            } else {
                let roles = repo::list_user_roles(&mut *tx, user.id)
                    .await
                    .map_err(|err| {
                        tracing::error!(error = %err, "failed to check user roles for OTP");
                        AppError::Internal
                    })?;
                !roles.iter().any(|r| r == "admin")
            }
        }
        (OtpPurposeDto::PasswordReset, Some(user)) => user.is_active && user.blocked_at.is_none(),
        (OtpPurposeDto::Login | OtpPurposeDto::PasswordReset, None) => false,
    };

    let code = OtpService::generate_code()?;
    let code_hash = state.otp.hash_code(&email, purpose, &code)?;
    let expires_at = now + TimeDuration::minutes(OTP_EXPIRY_MINUTES);
    let user_id = existing_user.as_ref().map(|u| u.id);

    repo::insert_otp_code(
        &mut tx, user_id, &email, purpose, &code_hash, ip_net, expires_at,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to persist OTP record");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit OTP request tx");
        AppError::Internal
    })?;

    if should_deliver {
        let subject = match payload.purpose {
            OtpPurposeDto::Signup => "Your Rabistha signup verification code",
            OtpPurposeDto::Login => "Your Rabistha login code",
            OtpPurposeDto::PasswordReset => "Your Rabistha password reset code",
        };
        let body_text = format!(
            "Your Rabistha verification code is {code}. It expires in {OTP_EXPIRY_MINUTES} minutes."
        );
        state
            .email
            .send(EmailMessage {
                to: email,
                subject: subject.to_owned(),
                text_body: body_text,
            })
            .await?;
    }

    Ok(GenericMessageResponse {
        message: "If the email is eligible, a verification code has been sent.".to_owned(),
    })
}

pub async fn signup(
    state: &AppState,
    payload: SignupPayload,
    meta: RequestMeta,
    guest_cart_token: Option<&str>,
) -> Result<CreatedSession, AppError> {
    validate_dto(&payload)?;
    validate_password_strength(&payload.password, 8)?;
    state
        .turnstile
        .verify(&payload.turnstile_token, meta.client_ip)
        .await?;

    let email = normalize_email(&payload.email);
    let full_name = payload.full_name.trim().to_owned();
    if full_name.is_empty() {
        return Err(AppError::bad_request("Full name is required."));
    }

    let password_hash = state.passwords.hash_password(payload.password).await?;
    let now = OffsetDateTime::now_utc();
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start signup tx");
        AppError::Internal
    })?;

    let otp_id = verify_otp_in_tx(state, &mut tx, &email, "signup", &payload.otp_code, now).await?;
    let Some(otp_id) = otp_id else {
        tx.commit().await.map_err(|err| {
            tracing::error!(error = %err, "failed to commit OTP attempt increment");
            AppError::Internal
        })?;
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    };

    if repo::find_user_by_email(&mut *tx, &email)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to check existing user during signup");
            AppError::Internal
        })?
        .is_some()
    {
        return Err(AppError::bad_request("Unable to complete registration."));
    }

    repo::mark_otp_consumed(&mut tx, otp_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to consume signup OTP");
            AppError::Internal
        })?;

    let user_id = repo::insert_customer_user(&mut tx, &email, &password_hash, &full_name)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to create user");
            AppError::Internal
        })?;

    repo::assign_role_by_name(&mut tx, user_id, "customer", None)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to assign customer role");
            AppError::Internal
        })?;

    let (raw_token, token_hash) = generate_session_token()?;
    let (idle_expires_at, expires_at) = session_expiries(state, now)?;

    repo::insert_session(
        &mut tx,
        user_id,
        &token_hash,
        payload.client_type.as_db_str(),
        meta.user_agent.as_deref(),
        meta.client_ip.map(IpNet::from),
        idle_expires_at,
        expires_at,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to create session during signup");
        AppError::Internal
    })?;

    let roles = repo::list_user_roles(&mut *tx, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user roles");
            AppError::Internal
        })?;
    let permissions = repo::list_user_permissions(&mut *tx, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user permissions");
            AppError::Internal
        })?;

    repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "auth.signup",
        "user",
        Some(&user_id.to_string()),
        json!({ "client_type": payload.client_type.as_db_str() }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write signup audit log");
        AppError::Internal
    })?;

    crate::modules::cart::service::merge_guest_cart_in_tx(&mut tx, user_id, guest_cart_token, now)
        .await?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit signup tx");
        AppError::Internal
    })?;

    let session_token = match payload.client_type {
        ClientTypeDto::Web => None,
        ClientTypeDto::Mobile => Some(raw_token.clone()),
    };

    Ok(CreatedSession {
        raw_token,
        response: AuthResponse {
            user: AuthUserDto {
                id: user_id,
                email,
                full_name,
                email_verified: true,
                roles,
                permissions,
            },
            session_token,
        },
    })
}

pub async fn login_with_password(
    state: &AppState,
    payload: LoginPayload,
    meta: RequestMeta,
    guest_cart_token: Option<&str>,
) -> Result<CreatedSession, AppError> {
    validate_dto(&payload)?;
    state
        .turnstile
        .verify(&payload.turnstile_token, meta.client_ip)
        .await?;

    let email = normalize_email(&payload.email);
    let user = repo::find_user_by_email(&state.db, &email)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lookup user for login");
            AppError::Internal
        })?;

    let Some(user) = user else {
        state.passwords.verify_dummy(payload.password).await?;
        return Err(AppError::unauthorized("Invalid credentials."));
    };

    let Some(stored_hash) = user.password_hash.clone() else {
        state.passwords.verify_dummy(payload.password).await?;
        return Err(AppError::unauthorized("Invalid credentials."));
    };

    let valid_pw = state
        .passwords
        .verify_password(payload.password, stored_hash)
        .await?;
    if !valid_pw {
        let _ = repo::insert_audit_log(
            &state.db,
            Some(user.id),
            meta.client_ip.map(IpNet::from),
            meta.request_id.as_deref(),
            "auth.login_failed",
            "user",
            Some(&user.id.to_string()),
            json!({ "reason": "bad_password" }),
        )
        .await;
        return Err(AppError::unauthorized("Invalid credentials."));
    }

    if !user.is_active || user.blocked_at.is_some() {
        let _ = repo::delete_all_user_sessions(&state.db, user.id).await;
        let _ = repo::insert_audit_log(
            &state.db,
            Some(user.id),
            meta.client_ip.map(IpNet::from),
            meta.request_id.as_deref(),
            "auth.login_blocked_rejected",
            "user",
            Some(&user.id.to_string()),
            json!({}),
        )
        .await;
        return Err(AppError::unauthorized("Invalid credentials."));
    }

    let roles = repo::list_user_roles(&state.db, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user roles");
            AppError::Internal
        })?;

    let is_admin = roles.iter().any(|r| r == "admin");
    if is_admin || user.totp_enabled {
        let (Some(secret_enc), Some(totp_code)) = (
            user.totp_secret_encrypted.as_deref(),
            payload.totp_code.as_deref(),
        ) else {
            return Err(AppError::unauthorized("Invalid credentials."));
        };

        if !state
            .totp
            .verify_encrypted(&user.email, secret_enc, totp_code)?
        {
            let _ = repo::insert_audit_log(
                &state.db,
                Some(user.id),
                meta.client_ip.map(IpNet::from),
                meta.request_id.as_deref(),
                "auth.totp_failed",
                "user",
                Some(&user.id.to_string()),
                json!({}),
            )
            .await;
            return Err(AppError::unauthorized("Invalid credentials."));
        }
    }

    issue_new_session(
        state,
        &user,
        roles,
        payload.client_type,
        meta,
        "auth.login",
        guest_cart_token,
    )
    .await
}

pub async fn login_with_otp(
    state: &AppState,
    payload: OtpLoginPayload,
    meta: RequestMeta,
    guest_cart_token: Option<&str>,
) -> Result<CreatedSession, AppError> {
    validate_dto(&payload)?;
    state
        .turnstile
        .verify(&payload.turnstile_token, meta.client_ip)
        .await?;

    let email = normalize_email(&payload.email);
    let now = OffsetDateTime::now_utc();
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start otp_login tx");
        AppError::Internal
    })?;

    let otp_id = verify_otp_in_tx(state, &mut tx, &email, "login", &payload.otp_code, now).await?;
    let Some(otp_id) = otp_id else {
        tx.commit().await.map_err(|err| {
            tracing::error!(error = %err, "failed to commit OTP attempt increment");
            AppError::Internal
        })?;
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    };

    let Some(user) = repo::find_user_by_email(&mut *tx, &email)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load user in otp_login");
            AppError::Internal
        })?
    else {
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    };

    if !user.is_active || user.blocked_at.is_some() || user.totp_enabled {
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    }

    let roles = repo::list_user_roles(&mut *tx, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load roles in otp_login");
            AppError::Internal
        })?;
    if roles.iter().any(|r| r == "admin") {
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    }

    repo::mark_otp_consumed(&mut tx, otp_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to consume login OTP");
            AppError::Internal
        })?;

    repo::mark_user_email_verified(&mut tx, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to mark user verified");
            AppError::Internal
        })?;

    let (raw_token, token_hash) = generate_session_token()?;
    let (idle_expires_at, expires_at) = session_expiries(state, now)?;

    repo::insert_session(
        &mut tx,
        user.id,
        &token_hash,
        payload.client_type.as_db_str(),
        meta.user_agent.as_deref(),
        meta.client_ip.map(IpNet::from),
        idle_expires_at,
        expires_at,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to insert session in otp_login");
        AppError::Internal
    })?;

    let permissions = repo::list_user_permissions(&mut *tx, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load permissions in otp_login");
            AppError::Internal
        })?;

    repo::insert_audit_log(
        &mut *tx,
        Some(user.id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "auth.otp_login",
        "user",
        Some(&user.id.to_string()),
        json!({ "client_type": payload.client_type.as_db_str() }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write otp_login audit log");
        AppError::Internal
    })?;

    crate::modules::cart::service::merge_guest_cart_in_tx(&mut tx, user.id, guest_cart_token, now)
        .await?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit otp_login tx");
        AppError::Internal
    })?;

    let session_token = match payload.client_type {
        ClientTypeDto::Web => None,
        ClientTypeDto::Mobile => Some(raw_token.clone()),
    };

    Ok(CreatedSession {
        raw_token,
        response: AuthResponse {
            user: AuthUserDto {
                id: user.id,
                email: user.email,
                full_name: user.full_name,
                email_verified: true,
                roles,
                permissions,
            },
            session_token,
        },
    })
}

pub async fn confirm_password_reset(
    state: &AppState,
    payload: PasswordResetConfirmPayload,
    meta: RequestMeta,
) -> Result<GenericMessageResponse, AppError> {
    validate_dto(&payload)?;
    validate_password_strength(&payload.new_password, 8)?;
    state
        .turnstile
        .verify(&payload.turnstile_token, meta.client_ip)
        .await?;

    let email = normalize_email(&payload.email);
    let new_hash = state.passwords.hash_password(payload.new_password).await?;
    let now = OffsetDateTime::now_utc();

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start password_reset tx");
        AppError::Internal
    })?;

    let otp_id = verify_otp_in_tx(
        state,
        &mut tx,
        &email,
        "password_reset",
        &payload.otp_code,
        now,
    )
    .await?;
    let Some(otp_id) = otp_id else {
        tx.commit().await.map_err(|err| {
            tracing::error!(error = %err, "failed to commit OTP attempt increment");
            AppError::Internal
        })?;
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    };

    let Some(user) = repo::find_user_by_email(&mut *tx, &email)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to find user in password reset");
            AppError::Internal
        })?
    else {
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    };

    if !user.is_active || user.blocked_at.is_some() {
        return Err(AppError::unauthorized(
            "Invalid or expired verification code.",
        ));
    }

    repo::mark_otp_consumed(&mut tx, otp_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to mark reset OTP consumed");
            AppError::Internal
        })?;

    repo::update_user_password(&mut tx, user.id, &new_hash)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to update user password");
            AppError::Internal
        })?;

    let deleted_sessions = repo::delete_all_user_sessions(&mut *tx, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to revoke user sessions on password reset");
            AppError::Internal
        })?;

    repo::insert_audit_log(
        &mut *tx,
        Some(user.id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "auth.password_reset",
        "user",
        Some(&user.id.to_string()),
        json!({ "revoked_sessions": deleted_sessions }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write password reset audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit password reset tx");
        AppError::Internal
    })?;

    Ok(GenericMessageResponse {
        message: "Password updated if the account is eligible.".to_owned(),
    })
}

pub async fn logout(
    state: &AppState,
    user_id: Uuid,
    token_hash: &[u8; 32],
    meta: RequestMeta,
) -> Result<GenericMessageResponse, AppError> {
    repo::delete_session_by_hash(&state.db, token_hash)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to delete session on logout");
            AppError::Internal
        })?;

    let _ = repo::insert_audit_log(
        &state.db,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "auth.logout",
        "user",
        Some(&user_id.to_string()),
        json!({}),
    )
    .await;

    Ok(GenericMessageResponse {
        message: "Logged out.".to_owned(),
    })
}

pub async fn revoke_sessions(
    state: &AppState,
    user_id: Uuid,
    current_session_id: Uuid,
    include_current: bool,
    meta: RequestMeta,
) -> Result<RevokeSessionsResponse, AppError> {
    let revoked_count = if include_current {
        repo::delete_all_user_sessions(&state.db, user_id).await
    } else {
        repo::delete_other_user_sessions(&state.db, user_id, current_session_id).await
    }
    .map_err(|err| {
        tracing::error!(error = %err, "failed to revoke user sessions");
        AppError::Internal
    })?;

    let _ = repo::insert_audit_log(
        &state.db,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "auth.sessions_revoked",
        "user",
        Some(&user_id.to_string()),
        json!({
            "include_current": include_current,
            "revoked_count": revoked_count,
        }),
    )
    .await;

    Ok(RevokeSessionsResponse {
        message: "Sessions updated.".to_owned(),
        revoked_count,
    })
}

pub async fn create_or_promote_admin(
    pool: &sqlx::PgPool,
    passwords: &PasswordService,
    totp: &TotpService,
    raw_email: &str,
    raw_full_name: &str,
    raw_password: String,
) -> Result<CreatedAdminInfo, AppError> {
    let email = normalize_email(raw_email);
    if !validator::ValidateEmail::validate_email(&email) {
        return Err(AppError::bad_request("Admin email address is invalid."));
    }
    validate_password_strength(&raw_password, 12)?;

    let full_name = raw_full_name.trim();
    let password_hash = passwords.hash_password(raw_password).await?;
    let (encrypted_totp, otpauth_url, base32_secret) = totp.generate_for_admin(&email)?;

    let mut tx = pool.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start create_admin tx");
        AppError::Internal
    })?;

    let user_id =
        repo::upsert_admin_user(&mut tx, &email, &password_hash, full_name, &encrypted_totp)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to upsert admin user");
                AppError::Internal
            })?;

    repo::assign_role_by_name(&mut tx, user_id, "admin", None)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to assign admin role");
            AppError::Internal
        })?;

    repo::delete_all_user_sessions(&mut *tx, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to revoke existing sessions for admin");
            AppError::Internal
        })?;

    repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        None,
        None,
        "admin.created",
        "user",
        Some(&user_id.to_string()),
        json!({ "via": "cli" }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write admin.created audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit create_admin tx");
        AppError::Internal
    })?;

    Ok(CreatedAdminInfo {
        user_id,
        email,
        otpauth_url,
        base32_secret,
    })
}

async fn verify_otp_in_tx(
    state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    email: &str,
    purpose: &str,
    otp_code: &str,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, AppError> {
    let Some(otp_row) = repo::lock_latest_active_otp(tx, email, purpose, now)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to lock OTP record");
            AppError::Internal
        })?
    else {
        return Ok(None);
    };

    if otp_row.attempts >= otp_row.max_attempts {
        return Ok(None);
    }

    let valid = state
        .otp
        .verify_hash(email, purpose, otp_code, &otp_row.code_hash)?;

    if !valid {
        repo::increment_otp_attempts(tx, otp_row.id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to increment OTP attempts");
                AppError::Internal
            })?;
        return Ok(None);
    }

    // Also store user_id correlation if present on otp_row (no-op check).
    let _ = otp_row.user_id;
    Ok(Some(otp_row.id))
}

async fn issue_new_session(
    state: &AppState,
    user: &repo::UserRow,
    roles: Vec<String>,
    client_type: ClientTypeDto,
    meta: RequestMeta,
    audit_action: &str,
    guest_cart_token: Option<&str>,
) -> Result<CreatedSession, AppError> {
    let now = OffsetDateTime::now_utc();
    let (raw_token, token_hash) = generate_session_token()?;
    let (idle_expires_at, expires_at) = session_expiries(state, now)?;

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to start session tx");
        AppError::Internal
    })?;

    repo::insert_session(
        &mut tx,
        user.id,
        &token_hash,
        client_type.as_db_str(),
        meta.user_agent.as_deref(),
        meta.client_ip.map(IpNet::from),
        idle_expires_at,
        expires_at,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to create session");
        AppError::Internal
    })?;

    let permissions = repo::list_user_permissions(&mut *tx, user.id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load permissions");
            AppError::Internal
        })?;

    repo::insert_audit_log(
        &mut *tx,
        Some(user.id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        audit_action,
        "user",
        Some(&user.id.to_string()),
        json!({ "client_type": client_type.as_db_str() }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write login audit log");
        AppError::Internal
    })?;

    crate::modules::cart::service::merge_guest_cart_in_tx(&mut tx, user.id, guest_cart_token, now)
        .await?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit session tx");
        AppError::Internal
    })?;

    let session_token = match client_type {
        ClientTypeDto::Web => None,
        ClientTypeDto::Mobile => Some(raw_token.clone()),
    };

    Ok(CreatedSession {
        raw_token,
        response: AuthResponse {
            user: AuthUserDto {
                id: user.id,
                email: user.email.clone(),
                full_name: user.full_name.clone(),
                email_verified: user.email_verified_at.is_some(),
                roles,
                permissions,
            },
            session_token,
        },
    })
}

fn session_expiries(
    state: &AppState,
    now: OffsetDateTime,
) -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    let idle_delta = TimeDuration::try_from(state.config.session_idle_duration)
        .map_err(|_| AppError::Internal)?;
    let abs_delta = TimeDuration::try_from(state.config.session_absolute_duration)
        .map_err(|_| AppError::Internal)?;
    let expires_at = now + abs_delta;
    let idle_expires_at = (now + idle_delta).min(expires_at);
    Ok((idle_expires_at, expires_at))
}
