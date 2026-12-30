use ipnet::IpNet;
use serde_json::json;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        auth::{
            dto::{AuthUserDto, GenericMessageResponse, MeResponse},
            repo as auth_repo,
        },
        users::{
            dto::{
                AddressDto, AddressResponse, AddressesListResponse, CreateAddressPayload,
                UpdateAddressPayload, UpdateMePayload,
            },
            repo,
        },
    },
    state::AppState,
};

const MAX_ADDRESSES_PER_USER: i64 = 20;

fn map_address_row(row: repo::AddressRow) -> AddressDto {
    AddressDto {
        id: row.id,
        label: row.label,
        recipient_name: row.recipient_name,
        phone: row.phone,
        line1: row.line1,
        line2: row.line2,
        landmark: row.landmark,
        city: row.city,
        state: row.state,
        pincode: row.pincode,
        country: row.country,
        is_default: row.is_default,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn push_field_error(fields: &mut ErrorFields, field: &str, message: &str) {
    fields
        .entry(field.to_owned())
        .or_default()
        .push(message.to_owned());
}

fn check_required_len(
    fields: &mut ErrorFields,
    field: &str,
    raw: &str,
    max_chars: usize,
) -> String {
    let trimmed = raw.trim().to_owned();
    if trimmed.is_empty() {
        push_field_error(fields, field, &format!("{field} is required"));
    } else if trimmed.chars().count() > max_chars {
        push_field_error(
            fields,
            field,
            &format!("{field} must be at most {max_chars} characters"),
        );
    }
    trimmed
}

fn check_optional_len(
    fields: &mut ErrorFields,
    field: &str,
    raw: &str,
    max_chars: usize,
) -> Option<String> {
    let trimmed = raw.trim().to_owned();
    if trimmed.is_empty() {
        None
    } else if trimmed.chars().count() > max_chars {
        push_field_error(
            fields,
            field,
            &format!("{field} must be at most {max_chars} characters"),
        );
        None
    } else {
        Some(trimmed)
    }
}

#[must_use]
pub fn is_valid_indian_pincode(pincode: &str) -> bool {
    let bytes = pincode.as_bytes();
    bytes.len() == 6 && matches!(bytes[0], b'1'..=b'9') && bytes.iter().all(u8::is_ascii_digit)
}

#[must_use]
pub fn is_valid_phone(phone: &str) -> bool {
    let bytes = phone.as_bytes();
    (9..=20).contains(&bytes.len())
        && (bytes[0].is_ascii_digit() || bytes[0] == b'+')
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_digit() || matches!(b, b' ' | b'-'))
}

#[allow(clippy::too_many_arguments)]
fn normalize_and_validate_address(
    label_raw: &str,
    recipient_raw: &str,
    phone_raw: &str,
    line1_raw: &str,
    line2_raw: Option<&str>,
    landmark_raw: Option<&str>,
    city_raw: &str,
    state_raw: &str,
    pincode_raw: &str,
) -> Result<NormalizedAddress, AppError> {
    let mut fields = ErrorFields::new();

    let label = label_raw.trim().to_owned();
    if label.chars().count() > 60 {
        push_field_error(&mut fields, "label", "label must be at most 60 characters");
    }

    let recipient_name = check_required_len(&mut fields, "recipient_name", recipient_raw, 120);
    let phone = phone_raw.trim().to_owned();
    if !is_valid_phone(&phone) {
        push_field_error(
            &mut fields,
            "phone",
            "must be a valid phone number (9-20 digits, +, spaces or hyphens)",
        );
    }

    let line1 = check_required_len(&mut fields, "line1", line1_raw, 200);
    let line2 = line2_raw.and_then(|v| check_optional_len(&mut fields, "line2", v, 200));
    let landmark = landmark_raw.and_then(|v| check_optional_len(&mut fields, "landmark", v, 160));
    let city = check_required_len(&mut fields, "city", city_raw, 100);
    let state = check_required_len(&mut fields, "state", state_raw, 100);

    let pincode = pincode_raw.trim().to_owned();
    if !is_valid_indian_pincode(&pincode) {
        push_field_error(
            &mut fields,
            "pincode",
            "must be a valid 6-digit Indian pincode",
        );
    }

    if !fields.is_empty() {
        return Err(AppError::validation("Validation failed.", fields));
    }

    Ok(NormalizedAddress {
        label,
        recipient_name,
        phone,
        line1,
        line2,
        landmark,
        city,
        state,
        pincode,
    })
}

struct NormalizedAddress {
    label: String,
    recipient_name: String,
    phone: String,
    line1: String,
    line2: Option<String>,
    landmark: Option<String>,
    city: String,
    state: String,
    pincode: String,
}

pub async fn update_me(
    state: &AppState,
    mut user: AuthUserDto,
    payload: UpdateMePayload,
    meta: RequestMeta,
) -> Result<MeResponse, AppError> {
    let full_name = payload.full_name.trim().to_owned();
    let mut fields = ErrorFields::new();
    if full_name.is_empty() || full_name.chars().count() > 120 {
        push_field_error(
            &mut fields,
            "full_name",
            "must be between 1 and 120 characters",
        );
        return Err(AppError::validation("Validation failed.", fields));
    }

    let updated = repo::update_user_full_name(&state.db, user.id, &full_name)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to update user profile");
            AppError::Internal
        })?;
    if !updated {
        return Err(AppError::not_found("Account not found."));
    }

    let _ = auth_repo::insert_audit_log(
        &state.db,
        Some(user.id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "user.profile_updated",
        "user",
        Some(&user.id.to_string()),
        json!({}),
    )
    .await;

    user.full_name = full_name;
    Ok(MeResponse { user })
}

pub async fn list_addresses(
    state: &AppState,
    user_id: uuid::Uuid,
) -> Result<AddressesListResponse, AppError> {
    let rows = repo::list_addresses_for_user(&state.db, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to list user addresses");
            AppError::Internal
        })?;

    Ok(AddressesListResponse {
        addresses: rows.into_iter().map(map_address_row).collect(),
    })
}

pub async fn create_address(
    state: &AppState,
    user_id: uuid::Uuid,
    payload: CreateAddressPayload,
    meta: RequestMeta,
) -> Result<AddressResponse, AppError> {
    let normalized = normalize_and_validate_address(
        payload.label.as_deref().unwrap_or(""),
        &payload.recipient_name,
        &payload.phone,
        &payload.line1,
        payload.line2.as_deref(),
        payload.landmark.as_deref(),
        &payload.city,
        &payload.state,
        &payload.pincode,
    )?;

    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin create_address tx");
        AppError::Internal
    })?;

    let count = repo::count_addresses_for_user(&mut tx, user_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to count user addresses");
            AppError::Internal
        })?;

    if count >= MAX_ADDRESSES_PER_USER {
        return Err(AppError::bad_request(
            "Maximum of 20 saved addresses allowed.",
        ));
    }

    let make_default = payload.is_default.unwrap_or(count == 0) || count == 0;
    if make_default {
        repo::clear_default_addresses(&mut tx, user_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to clear default address");
                AppError::Internal
            })?;
    }

    let row = repo::insert_address(
        &mut tx,
        user_id,
        &normalized.label,
        &normalized.recipient_name,
        &normalized.phone,
        &normalized.line1,
        normalized.line2.as_deref(),
        normalized.landmark.as_deref(),
        &normalized.city,
        &normalized.state,
        &normalized.pincode,
        make_default,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to insert address");
        AppError::Internal
    })?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "address.created",
        "address",
        Some(&row.id.to_string()),
        json!({ "is_default": row.is_default }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write address.created audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit create_address tx");
        AppError::Internal
    })?;

    Ok(AddressResponse {
        address: map_address_row(row),
    })
}

pub async fn update_address(
    state: &AppState,
    user_id: uuid::Uuid,
    address_id: uuid::Uuid,
    payload: UpdateAddressPayload,
    meta: RequestMeta,
) -> Result<AddressResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin update_address tx");
        AppError::Internal
    })?;

    let Some(existing) = repo::lock_address_for_user(&mut tx, user_id, address_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to load address for update");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Address not found."));
    };

    let merged_line2 = match payload.line2.as_deref() {
        Some(raw) => Some(raw),
        None => existing.line2.as_deref(),
    };
    let merged_landmark = match payload.landmark.as_deref() {
        Some(raw) => Some(raw),
        None => existing.landmark.as_deref(),
    };

    let normalized = normalize_and_validate_address(
        payload.label.as_deref().unwrap_or(&existing.label),
        payload
            .recipient_name
            .as_deref()
            .unwrap_or(&existing.recipient_name),
        payload.phone.as_deref().unwrap_or(&existing.phone),
        payload.line1.as_deref().unwrap_or(&existing.line1),
        merged_line2,
        merged_landmark,
        payload.city.as_deref().unwrap_or(&existing.city),
        payload.state.as_deref().unwrap_or(&existing.state),
        payload.pincode.as_deref().unwrap_or(&existing.pincode),
    )?;

    let next_default = payload.is_default.unwrap_or(existing.is_default);
    if next_default && !existing.is_default {
        repo::clear_default_addresses(&mut tx, user_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to clear previous default address");
                AppError::Internal
            })?;
    }

    let Some(updated) = repo::update_address_for_user(
        &mut tx,
        user_id,
        address_id,
        &normalized.label,
        &normalized.recipient_name,
        &normalized.phone,
        &normalized.line1,
        normalized.line2.as_deref(),
        normalized.landmark.as_deref(),
        &normalized.city,
        &normalized.state,
        &normalized.pincode,
        next_default,
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to update address");
        AppError::Internal
    })?
    else {
        return Err(AppError::not_found("Address not found."));
    };

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "address.updated",
        "address",
        Some(&updated.id.to_string()),
        json!({ "is_default": updated.is_default }),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write address.updated audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit update_address tx");
        AppError::Internal
    })?;

    Ok(AddressResponse {
        address: map_address_row(updated),
    })
}

pub async fn delete_address(
    state: &AppState,
    user_id: uuid::Uuid,
    address_id: uuid::Uuid,
    meta: RequestMeta,
) -> Result<GenericMessageResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(|err| {
        tracing::error!(error = %err, "failed to begin delete_address tx");
        AppError::Internal
    })?;

    let Some(was_default) = repo::delete_address_for_user(&mut tx, user_id, address_id)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "failed to delete address");
            AppError::Internal
        })?
    else {
        return Err(AppError::not_found("Address not found."));
    };

    if was_default {
        repo::promote_latest_address_as_default(&mut tx, user_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "failed to promote next default address");
                AppError::Internal
            })?;
    }

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "address.deleted",
        "address",
        Some(&address_id.to_string()),
        json!({}),
    )
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "failed to write address.deleted audit log");
        AppError::Internal
    })?;

    tx.commit().await.map_err(|err| {
        tracing::error!(error = %err, "failed to commit delete_address tx");
        AppError::Internal
    })?;

    Ok(GenericMessageResponse {
        message: "Address deleted.".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_indian_pincodes_and_phones() {
        assert!(is_valid_indian_pincode("560001"));
        assert!(is_valid_indian_pincode("110001"));
        assert!(!is_valid_indian_pincode("010001"));
        assert!(!is_valid_indian_pincode("56001"));
        assert!(!is_valid_indian_pincode("5600012"));
        assert!(!is_valid_indian_pincode("56A001"));

        assert!(is_valid_phone("+91 9876543210"));
        assert!(is_valid_phone("9876543210"));
        assert!(!is_valid_phone("12345"));
        assert!(!is_valid_phone("abc987654321"));
    }
}
