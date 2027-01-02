use std::collections::{BTreeMap, BTreeSet};

use ipnet::IpNet;
use serde_json::json;
use time::{Duration as TimeDuration, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    middleware::RequestMeta,
    modules::{
        admin::service::{DEFAULT_PAGE_LIMIT, MAX_PAGE_LIMIT, decode_cursor, encode_cursor},
        auth::repo as auth_repo,
        media::vips_proc::{AllowedImageMime, image_job_semaphore, sanitize_private_image_to_webp},
        orders::repo::{self as orders_repo, OrderItemRow, OrderRow},
        payments::{
            dto::{AdminRefundItemInput, CreateAdminRefundPayload},
            repo as payments_repo,
            service::{create_admin_refund_with_key_prefix, notify_order_email_for_user},
        },
        returns::{
            dto::{
                AdminApproveReturnPayload, AdminRejectReturnPayload, AdminReturnsListResponse,
                AdminReturnsQuery, CreateReturnRequestPayload, CustomerReturnsListResponse,
                PresignReturnPhotoPayload, PresignedReturnPhotoResponse, ReturnPhotoDto,
                ReturnRequestDto, ReturnRequestItemDto, ReturnRequestResponse,
                ReturnRequestSummaryDto, ReturnSettingsDto, ReturnSettingsResponse,
                UpdateReturnSettingsPayload, UploadReturnPhotoResponse,
            },
            repo::{
                self, ReturnPhotoRow, ReturnRequestRow, ReturnRequestSummaryRow, ReturnSettingsRow,
            },
            storage::{PrivateMediaStorage, PrivateObjectBytes},
        },
    },
    state::AppState,
};

pub const MAX_RETURN_PHOTO_BYTES: usize = 10_485_760;

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "returns database operation failed");
    AppError::Internal
}

fn push_err(fields: &mut ErrorFields, field: &str, msg: &str) {
    fields
        .entry(field.to_owned())
        .or_default()
        .push(msg.to_owned());
}

fn generate_return_number(now: OffsetDateTime) -> Result<String, AppError> {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let ist = UtcOffset::from_hms(5, 30, 0).unwrap_or(UtcOffset::UTC);
    let local = now.to_offset(ist);
    let y = local.year();
    let m = local.month() as u8;
    let d = local.day();

    let mut rand_bytes = [0_u8; 8];
    getrandom::fill(&mut rand_bytes).map_err(|err| {
        tracing::error!(error = %err, "failed reading CSPRNG bytes for return number");
        AppError::Internal
    })?;
    let mut suffix = String::with_capacity(8);
    for b in rand_bytes {
        suffix.push(ALPHABET[usize::from(b) % ALPHABET.len()] as char);
    }
    Ok(format!("RET-{y:04}{m:02}{d:02}-{suffix}"))
}

#[must_use]
pub fn map_return_summary(row: ReturnRequestSummaryRow) -> ReturnRequestSummaryDto {
    ReturnRequestSummaryDto {
        id: row.id,
        return_number: row.return_number,
        order_id: row.order_id,
        order_number: row.order_number,
        customer_name: row.customer_name,
        customer_email: row.customer_email,
        status: row.status,
        reason_category: row.reason_category,
        item_count: row.item_count,
        photo_count: row.photo_count,
        requested_at: row.requested_at,
        decided_at: row.decided_at,
    }
}

#[must_use]
pub fn compute_return_deadline(
    order: &OrderRow,
    return_window_days: i32,
) -> Option<OffsetDateTime> {
    if order.status != "delivered" {
        return None;
    }
    order
        .delivered_at
        .map(|delivered_at| delivered_at + TimeDuration::days(i64::from(return_window_days)))
}

fn validate_order_eligible_for_return(
    order: &OrderRow,
    settings: &ReturnSettingsRow,
    now: OffsetDateTime,
) -> Result<OffsetDateTime, AppError> {
    if order.status != "delivered" {
        return Err(AppError::conflict(
            "Returns can only be requested after an order has been delivered.",
        ));
    }
    let Some(deadline) = compute_return_deadline(order, settings.return_window_days) else {
        return Err(AppError::conflict(
            "Order delivery timestamp is missing; unable to verify return eligibility.",
        ));
    };
    if now > deadline {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "order_id",
            &format!(
                "Return window expired {} days after delivery.",
                settings.return_window_days
            ),
        );
        return Err(AppError::validation(
            format!(
                "The {}-day return window for defective or torn items has closed for this order.",
                settings.return_window_days
            ),
            fields,
        ));
    }
    Ok(deadline)
}

fn map_photo_dto(
    storage: &dyn PrivateMediaStorage,
    return_request_id: Uuid,
    row: ReturnPhotoRow,
) -> ReturnPhotoDto {
    let signed_url = storage
        .create_signed_read_url(&row.storage_key, 300)
        .ok()
        .flatten();
    ReturnPhotoDto {
        id: row.id,
        content_type: row.content_type,
        byte_size: row.byte_size,
        view_path: format!("/api/v1/returns/{return_request_id}/photos/{}", row.id),
        signed_url,
        created_at: row.created_at,
    }
}

async fn build_return_dto(
    state: &AppState,
    row: ReturnRequestRow,
) -> Result<ReturnRequestDto, AppError> {
    let item_rows = repo::load_return_items(&state.db, row.id)
        .await
        .map_err(db_err)?;
    let photo_rows = repo::load_return_photos(&state.db, row.id)
        .await
        .map_err(db_err)?;

    let items = item_rows
        .into_iter()
        .map(|i| ReturnRequestItemDto {
            id: i.id,
            order_item_id: i.order_item_id,
            sku: i.sku,
            product_title: i.product_title,
            color_name: i.color_name,
            size_code: i.size_code,
            is_custom_size: i.is_custom_size,
            quantity: i.quantity,
            restock_qty: i.restock_qty,
            unit_inclusive_paise: i.unit_inclusive_paise,
            line_total_paise: i.unit_inclusive_paise * i.quantity as i64,
        })
        .collect();

    let photos = photo_rows
        .into_iter()
        .map(|p| map_photo_dto(state.private_storage.as_ref(), row.id, p))
        .collect();

    Ok(ReturnRequestDto {
        id: row.id,
        return_number: row.return_number,
        order_id: row.order_id,
        order_number: row.order_number,
        customer_name: row.customer_name,
        customer_email: row.customer_email,
        status: row.status,
        reason_category: row.reason_category,
        customer_note: row.customer_note,
        admin_decision_reason: row.admin_decision_reason,
        restock_items: row.restock_items,
        shipping_refund_paise: row.shipping_refund_paise,
        refund_id: row.refund_id,
        credit_note_number: row.credit_note_number,
        requested_at: row.requested_at,
        decided_at: row.decided_at,
        completed_at: row.completed_at,
        items,
        photos,
    })
}

pub async fn get_return_settings(state: &AppState) -> Result<ReturnSettingsResponse, AppError> {
    let row = repo::load_settings(&state.db).await.map_err(db_err)?;
    Ok(ReturnSettingsResponse {
        settings: ReturnSettingsDto {
            return_window_days: row.return_window_days,
            max_photos_per_return: row.max_photos_per_return,
            private_storage_mode: state.private_storage.mode().to_owned(),
            updated_at: row.updated_at,
        },
    })
}

pub async fn update_return_settings(
    state: &AppState,
    admin_id: Uuid,
    payload: UpdateReturnSettingsPayload,
    meta: RequestMeta,
) -> Result<ReturnSettingsResponse, AppError> {
    let mut fields = ErrorFields::new();
    if !(1..=30).contains(&payload.return_window_days) {
        push_err(
            &mut fields,
            "return_window_days",
            "Return window must be between 1 and 30 days.",
        );
    }
    if !(1..=10).contains(&payload.max_photos_per_return) {
        push_err(
            &mut fields,
            "max_photos_per_return",
            "Max photos per return must be between 1 and 10.",
        );
    }
    if !fields.is_empty() {
        return Err(AppError::validation(
            "Invalid return policy settings.",
            fields,
        ));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = repo::update_settings_tx(
        &mut tx,
        payload.return_window_days,
        payload.max_photos_per_return,
        admin_id,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "returns.settings.updated",
        "store_return_settings",
        Some("1"),
        json!({
            "return_window_days": row.return_window_days,
            "max_photos_per_return": row.max_photos_per_return,
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(ReturnSettingsResponse {
        settings: ReturnSettingsDto {
            return_window_days: row.return_window_days,
            max_photos_per_return: row.max_photos_per_return,
            private_storage_mode: state.private_storage.mode().to_owned(),
            updated_at: row.updated_at,
        },
    })
}

pub async fn presign_return_photo(
    state: &AppState,
    user_id: Uuid,
    payload: PresignReturnPhotoPayload,
) -> Result<PresignedReturnPhotoResponse, AppError> {
    if !state.private_storage.supports_presigned_upload() {
        return Err(AppError::bad_request(
            "Presigned R2 upload is not active; upload photo directly via /returns/photos.",
        ));
    }

    let clean_ct = payload.content_type.trim().to_ascii_lowercase();
    let ext = match clean_ct.as_str() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        _ => {
            return Err(AppError::validation(
                "Only JPEG, PNG, or WebP evidence photos are accepted.",
                ErrorFields::new(),
            ));
        }
    };

    let max_bytes = (state.config.media_max_upload_bytes).min(MAX_RETURN_PHOTO_BYTES) as i64;
    if payload.byte_size < 1 || payload.byte_size > max_bytes {
        return Err(AppError::PayloadTooLarge);
    }

    let order = orders_repo::find_order_for_user(&state.db, payload.order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;
    let settings = repo::load_settings(&state.db).await.map_err(db_err)?;
    let _ = validate_order_eligible_for_return(&order, &settings, OffsetDateTime::now_utc())?;

    let photo_id = Uuid::new_v4();
    let storage_key = format!("returns/{user_id}/{}/{photo_id}.{ext}", order.id);

    let spec = state
        .private_storage
        .create_presigned_upload(&storage_key, &clean_ct, payload.byte_size as u64, 600)
        .await?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let staged_count = repo::count_staged_photos_for_order_tx(&mut tx, user_id, order.id)
        .await
        .map_err(db_err)?;
    if staged_count >= 15 {
        return Err(AppError::bad_request(
            "Too many uncommitted photos staged for this order; submit or wait before adding more.",
        ));
    }

    repo::insert_staged_photo_tx(
        &mut tx,
        repo::NewStagedReturnPhoto {
            id: photo_id,
            user_id,
            order_id: order.id,
            storage_key: &storage_key,
            storage_provider: state.private_storage.mode(),
            content_type: &clean_ct,
            byte_size: payload.byte_size,
            verified: false,
        },
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(PresignedReturnPhotoResponse {
        photo_id,
        upload_url: spec.upload_url,
        required_headers: spec.required_headers,
        expires_in_secs: spec.expires_in_secs,
    })
}

pub async fn upload_local_return_photo(
    state: &AppState,
    user_id: Uuid,
    order_id: Uuid,
    bytes: Vec<u8>,
) -> Result<UploadReturnPhotoResponse, AppError> {
    if state.private_storage.supports_presigned_upload() {
        return Err(AppError::bad_request(
            "Direct multipart upload is disabled when Cloudflare R2 presigned uploads are enabled.",
        ));
    }

    let order = orders_repo::find_order_for_user(&state.db, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;
    let settings = repo::load_settings(&state.db).await.map_err(db_err)?;
    let _ = validate_order_eligible_for_return(&order, &settings, OffsetDateTime::now_utc())?;

    let max_bytes = state
        .config
        .media_max_upload_bytes
        .min(MAX_RETURN_PHOTO_BYTES);
    if bytes.is_empty() {
        return Err(AppError::validation(
            "Uploaded photo cannot be empty.",
            ErrorFields::new(),
        ));
    }
    if bytes.len() > max_bytes {
        return Err(AppError::PayloadTooLarge);
    }

    let mime = AllowedImageMime::sniff_from_bytes(&bytes).ok_or_else(|| {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "file",
            "Unsupported image format. Only JPEG, PNG, and WebP photos are allowed.",
        );
        AppError::validation("Unsupported return evidence file type.", fields)
    })?;

    let _permit = image_job_semaphore().acquire().await.map_err(|_| {
        tracing::error!("image job semaphore closed");
        AppError::Internal
    })?;
    let max_pixels = state.config.media_max_pixels;
    let sanitized_webp = tokio::task::spawn_blocking(move || {
        sanitize_private_image_to_webp(&bytes, mime, max_pixels)
    })
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "return photo blocking sanitization task failed");
        AppError::Internal
    })?
    .map_err(|reason| {
        let mut fields = ErrorFields::new();
        push_err(&mut fields, "file", &reason);
        AppError::validation("Invalid return photo.", fields)
    })?;

    let photo_id = Uuid::new_v4();
    let storage_key = format!("returns/{user_id}/{order_id}/{photo_id}.webp");
    let byte_size = i64::try_from(sanitized_webp.len()).map_err(|_| AppError::Internal)?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let staged_count = repo::count_staged_photos_for_order_tx(&mut tx, user_id, order_id)
        .await
        .map_err(db_err)?;
    if staged_count >= 15 {
        return Err(AppError::bad_request(
            "Too many uncommitted photos staged for this order.",
        ));
    }

    state
        .private_storage
        .put_local_object(&storage_key, &sanitized_webp)
        .await?;

    repo::insert_staged_photo_tx(
        &mut tx,
        repo::NewStagedReturnPhoto {
            id: photo_id,
            user_id,
            order_id,
            storage_key: &storage_key,
            storage_provider: state.private_storage.mode(),
            content_type: "image/webp",
            byte_size,
            verified: true,
        },
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(UploadReturnPhotoResponse {
        photo_id,
        content_type: "image/webp".to_owned(),
        byte_size,
    })
}

pub async fn create_return_request(
    state: &AppState,
    user_id: Uuid,
    order_id: Uuid,
    payload: CreateReturnRequestPayload,
    meta: RequestMeta,
) -> Result<ReturnRequestResponse, AppError> {
    let reason_category = payload.reason_category.trim().to_ascii_lowercase();
    let customer_note = payload.customer_note.trim();

    let mut fields = ErrorFields::new();
    if !matches!(reason_category.as_str(), "defective" | "torn") {
        push_err(
            &mut fields,
            "reason_category",
            "Only defective or torn garments are eligible for return.",
        );
    }
    if !(5..=1000).contains(&customer_note.len()) {
        push_err(
            &mut fields,
            "customer_note",
            "Describe the defect or tear in 5 to 1000 characters.",
        );
    }
    if payload.items.is_empty() {
        push_err(
            &mut fields,
            "items",
            "Select at least one garment item to return.",
        );
    }
    if payload.photo_ids.is_empty() {
        push_err(
            &mut fields,
            "photo_ids",
            "Upload at least one photo showing the defective or torn garment.",
        );
    }

    let settings = repo::load_settings(&state.db).await.map_err(db_err)?;
    if payload.photo_ids.len() > usize::try_from(settings.max_photos_per_return).unwrap_or(5) {
        push_err(
            &mut fields,
            "photo_ids",
            &format!(
                "You can attach up to {} photos per return request.",
                settings.max_photos_per_return
            ),
        );
    }

    let mut seen_items = BTreeSet::new();
    for item in &payload.items {
        if item.quantity <= 0 {
            push_err(&mut fields, "items", "Return quantity must be at least 1.");
            break;
        }
        if !seen_items.insert(item.order_item_id) {
            push_err(
                &mut fields,
                "items",
                "Duplicate garment item in return request.",
            );
            break;
        }
    }

    let mut seen_photos = BTreeSet::new();
    for pid in &payload.photo_ids {
        if !seen_photos.insert(*pid) {
            push_err(&mut fields, "photo_ids", "Duplicate photo ID in request.");
            break;
        }
    }

    if !fields.is_empty() {
        return Err(AppError::validation(
            "Invalid return request details.",
            fields,
        ));
    }

    let now = OffsetDateTime::now_utc();
    let order_preview = orders_repo::find_order_for_user(&state.db, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;
    let _ = validate_order_eligible_for_return(&order_preview, &settings, now)?;

    // Verify any unverified presigned R2 photos outside the DB row lock transaction.
    let staged_candidates =
        repo::find_staged_photos_for_user_order(&state.db, user_id, order_id, &payload.photo_ids)
            .await
            .map_err(db_err)?;
    if staged_candidates.len() != payload.photo_ids.len() {
        return Err(AppError::bad_request(
            "One or more evidence photos are missing, already attached, or do not belong to this order.",
        ));
    }
    let max_photo_bytes = state
        .config
        .media_max_upload_bytes
        .min(MAX_RETURN_PHOTO_BYTES) as u64;
    let mut verified_sizes: Vec<(Uuid, i64)> = Vec::new();
    for photo in &staged_candidates {
        if !photo.verified {
            let actual_bytes = state
                .private_storage
                .verify_uploaded_object(&photo.storage_key, &photo.content_type, max_photo_bytes)
                .await?;
            verified_sizes.push((
                photo.id,
                i64::try_from(actual_bytes).unwrap_or(photo.byte_size),
            ));
        }
    }

    let return_number = generate_return_number(now)?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let order = orders_repo::lock_order_for_user(&mut tx, order_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Order not found."))?;
    let _ = validate_order_eligible_for_return(&order, &settings, now)?;

    let locked_photos =
        repo::lock_staged_photos_for_attach_tx(&mut tx, user_id, order.id, &payload.photo_ids)
            .await
            .map_err(db_err)?;
    if locked_photos.len() != payload.photo_ids.len() {
        return Err(AppError::conflict(
            "Evidence photos were modified concurrently; please retry.",
        ));
    }

    let order_items = orders_repo::load_order_items(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let items_by_id: BTreeMap<Uuid, &OrderItemRow> =
        order_items.iter().map(|i| (i.id, i)).collect();

    let refund_totals = orders_repo::load_order_item_refund_totals(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let refunded_map: BTreeMap<Uuid, i32> = refund_totals
        .into_iter()
        .map(|t| (t.order_item_id, t.refunded_qty as i32))
        .collect();

    let active_return_totals = repo::load_active_requested_qtys_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    let requested_map: BTreeMap<Uuid, i32> = active_return_totals
        .into_iter()
        .map(|t| (t.order_item_id, t.requested_qty as i32))
        .collect();

    for req_item in &payload.items {
        let Some(oi) = items_by_id.get(&req_item.order_item_id).copied() else {
            return Err(AppError::not_found(
                "One of the selected items does not belong to this order.",
            ));
        };
        let refunded = refunded_map.get(&oi.id).copied().unwrap_or(0);
        let active_req = requested_map.get(&oi.id).copied().unwrap_or(0);
        let remaining = (oi.quantity - refunded - active_req).max(0);
        if req_item.quantity > remaining {
            return Err(AppError::conflict(format!(
                "Cannot request return for {} unit(s) of {}; only {} eligible unit(s) remain.",
                req_item.quantity, oi.product_title, remaining
            )));
        }
    }

    let return_id = repo::insert_return_request_tx(
        &mut tx,
        &return_number,
        order.id,
        user_id,
        &reason_category,
        customer_note,
    )
    .await
    .map_err(db_err)?;

    for req_item in &payload.items {
        repo::insert_return_request_item_tx(
            &mut tx,
            return_id,
            req_item.order_item_id,
            req_item.quantity,
        )
        .await
        .map_err(db_err)?;
    }

    repo::attach_photos_to_return_tx(&mut tx, return_id, &payload.photo_ids, &verified_sizes)
        .await
        .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(user_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "return.requested",
        "return_requests",
        Some(&return_id.to_string()),
        json!({
            "return_number": return_number,
            "order_id": order.id,
            "order_number": order.order_number,
            "reason_category": reason_category,
            "photo_count": payload.photo_ids.len(),
        }),
    )
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    notify_order_email_for_user(
        state,
        user_id,
        &format!("Rabistha Return Request Received: {return_number}"),
        &format!(
            "We have received your defective/torn return request {return_number} for order {}. Our team will review your photos and update you shortly.",
            order.order_number
        ),
    )
    .await;

    let created = repo::find_return_for_user(&state.db, return_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;

    Ok(ReturnRequestResponse {
        return_request: build_return_dto(state, created).await?,
    })
}

pub async fn list_customer_returns(
    state: &AppState,
    user_id: Uuid,
) -> Result<CustomerReturnsListResponse, AppError> {
    let rows = repo::list_returns_for_user(&state.db, user_id)
        .await
        .map_err(db_err)?;
    Ok(CustomerReturnsListResponse {
        items: rows.into_iter().map(map_return_summary).collect(),
    })
}

pub async fn get_customer_return_detail(
    state: &AppState,
    user_id: Uuid,
    return_id: Uuid,
) -> Result<ReturnRequestResponse, AppError> {
    let row = repo::find_return_for_user(&state.db, return_id, user_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return request not found."))?;
    Ok(ReturnRequestResponse {
        return_request: build_return_dto(state, row).await?,
    })
}

pub async fn get_authorized_return_photo(
    state: &AppState,
    caller_id: Uuid,
    can_read_any: bool,
    return_id: Uuid,
    photo_id: Uuid,
) -> Result<PrivateObjectBytes, AppError> {
    let ret = repo::find_return_by_id(&state.db, return_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return photo not found."))?;
    if !can_read_any && ret.user_id != caller_id {
        return Err(AppError::not_found("Return photo not found."));
    }

    let photo = repo::find_return_photo(&state.db, return_id, photo_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return photo not found."))?;

    state
        .private_storage
        .read_object(&photo.storage_key, &photo.content_type)
        .await
}

pub async fn list_admin_returns(
    state: &AppState,
    query: AdminReturnsQuery,
) -> Result<AdminReturnsListResponse, AppError> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
        return Err(AppError::bad_request(format!(
            "limit must be between 1 and {MAX_PAGE_LIMIT}."
        )));
    }
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(st) = status
        && !matches!(st, "requested" | "approved" | "rejected" | "completed")
    {
        return Err(AppError::bad_request("Unsupported return status filter."));
    }
    let search = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(q_str) = search
        && q_str.len() > 80
    {
        return Err(AppError::bad_request(
            "Search query must be 80 characters or fewer.",
        ));
    }

    let (cursor_ts, cursor_id) = match query.cursor.as_deref() {
        Some(c) if !c.trim().is_empty() => {
            let (ts, id) = decode_cursor(c)?;
            (Some(ts), Some(id))
        }
        _ => (None, None),
    };

    let mut rows =
        repo::list_admin_returns(&state.db, status, search, cursor_ts, cursor_id, limit + 1)
            .await
            .map_err(db_err)?;

    let has_more = rows.len() > limit as usize;
    if has_more {
        rows.truncate(limit as usize);
    }
    let next_cursor = if has_more {
        rows.last().map(|r| encode_cursor(r.requested_at, r.id))
    } else {
        None
    };

    Ok(AdminReturnsListResponse {
        items: rows.into_iter().map(map_return_summary).collect(),
        next_cursor,
    })
}

pub async fn get_admin_return_detail(
    state: &AppState,
    return_id: Uuid,
) -> Result<ReturnRequestResponse, AppError> {
    let row = repo::find_return_by_id(&state.db, return_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return request not found."))?;
    Ok(ReturnRequestResponse {
        return_request: build_return_dto(state, row).await?,
    })
}

pub async fn reject_return_request(
    state: &AppState,
    admin_id: Uuid,
    return_id: Uuid,
    payload: AdminRejectReturnPayload,
    meta: RequestMeta,
) -> Result<ReturnRequestResponse, AppError> {
    let clean_reason = payload.reason.trim();
    if !(3..=300).contains(&clean_reason.len()) {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "reason",
            "Rejection reason must be between 3 and 300 characters.",
        );
        return Err(AppError::validation("Invalid rejection details.", fields));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = repo::lock_return_for_decision_tx(&mut tx, return_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return request not found."))?;
    if row.status != "requested" {
        return Err(AppError::conflict(
            "Only requested returns can be rejected.",
        ));
    }

    repo::mark_return_rejected_tx(&mut tx, row.id, admin_id, clean_reason)
        .await
        .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "return.rejected",
        "return_requests",
        Some(&row.id.to_string()),
        json!({
            "return_number": row.return_number,
            "order_number": row.order_number,
            "reason": clean_reason,
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    notify_order_email_for_user(
        state,
        row.user_id,
        &format!("Rabistha Return Request Update: {}", row.return_number),
        &format!(
            "Your return request {} for order {} was not approved. Reason: {}",
            row.return_number, row.order_number, clean_reason
        ),
    )
    .await;

    get_admin_return_detail(state, row.id).await
}

pub async fn approve_return_request(
    state: &AppState,
    admin_id: Uuid,
    return_id: Uuid,
    payload: AdminApproveReturnPayload,
    meta: RequestMeta,
) -> Result<ReturnRequestResponse, AppError> {
    let clean_reason = payload.reason.trim();
    if !(3..=300).contains(&clean_reason.len()) {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "reason",
            "Approval note must be between 3 and 300 characters.",
        );
        return Err(AppError::validation("Invalid approval details.", fields));
    }
    if payload.shipping_refund_paise < 0 {
        return Err(AppError::bad_request(
            "Shipping refund amount cannot be negative.",
        ));
    }

    let restock_set: BTreeSet<Uuid> = payload.restock_item_ids.iter().copied().collect();

    let mut tx = state.db.begin().await.map_err(db_err)?;
    let row = repo::lock_return_for_decision_tx(&mut tx, return_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Return request not found."))?;
    if row.status != "requested" {
        return Err(AppError::conflict(
            "Return request has already been decided.",
        ));
    }

    let order = payments_repo::lock_order_by_id_tx(&mut tx, row.order_id)
        .await
        .map_err(db_err)?
        .ok_or(AppError::Internal)?;
    let return_items = repo::load_return_items(&mut *tx, row.id)
        .await
        .map_err(db_err)?;
    let order_items = orders_repo::load_order_items(&mut *tx, order.id)
        .await
        .map_err(db_err)?;
    let order_item_map: BTreeMap<Uuid, &OrderItemRow> =
        order_items.iter().map(|i| (i.id, i)).collect();

    let return_item_ids: BTreeSet<Uuid> = return_items.iter().map(|ri| ri.order_item_id).collect();
    for rid in &restock_set {
        if !return_item_ids.contains(rid) {
            return Err(AppError::bad_request(
                "Selected restock item is not part of this return request.",
            ));
        }
        if order_item_map
            .get(rid)
            .is_some_and(|oi| oi.is_custom_size || oi.variant_id.is_none())
        {
            let mut fields = ErrorFields::new();
            push_err(
                &mut fields,
                "restock_item_ids",
                "Custom-tailored items cannot be restocked into ready inventory.",
            );
            return Err(AppError::validation(
                "Invalid manual restock selection.",
                fields,
            ));
        }
    }

    let committed_shipping = payments_repo::sum_committed_shipping_refunds_tx(&mut tx, order.id)
        .await
        .map_err(db_err)?;
    let rem_shipping = (order.shipping_paise - committed_shipping).max(0);
    if payload.shipping_refund_paise > rem_shipping {
        return Err(AppError::conflict(format!(
            "Requested shipping refund exceeds remaining refundable shipping balance ({rem_shipping} paise)."
        )));
    }

    let any_restock = !restock_set.is_empty();
    let claimed = repo::claim_return_for_approval_tx(
        &mut tx,
        row.id,
        admin_id,
        clean_reason,
        any_restock,
        payload.shipping_refund_paise,
    )
    .await
    .map_err(db_err)?;
    if !claimed {
        return Err(AppError::conflict(
            "Return request was modified concurrently.",
        ));
    }
    tx.commit().await.map_err(db_err)?;

    let refund_items: Vec<AdminRefundItemInput> = return_items
        .iter()
        .map(|ri| AdminRefundItemInput {
            order_item_id: ri.order_item_id,
            quantity: ri.quantity,
            restock: restock_set.contains(&ri.order_item_id),
        })
        .collect();
    let restocked_order_item_ids: Vec<Uuid> = refund_items
        .iter()
        .filter(|i| i.restock)
        .map(|i| i.order_item_id)
        .collect();

    let refund_res = create_admin_refund_with_key_prefix(
        state,
        admin_id,
        row.order_id,
        CreateAdminRefundPayload {
            reason: format!("Approved return {}: {clean_reason}", row.return_number),
            items: refund_items,
            shipping_refund_paise: payload.shipping_refund_paise,
            custom_amount_paise: None,
            restock_items: false,
        },
        "ret",
        "return.approved.refund",
        meta.clone(),
    )
    .await?;

    let is_completed = refund_res.refund.status == "processed";
    let mut tx2 = state.db.begin().await.map_err(db_err)?;
    repo::mark_return_approved_or_completed_tx(
        &mut tx2,
        row.id,
        admin_id,
        clean_reason,
        any_restock,
        payload.shipping_refund_paise,
        refund_res.refund.id,
        is_completed,
        &restocked_order_item_ids,
    )
    .await
    .map_err(db_err)?;

    auth_repo::insert_audit_log(
        &mut *tx2,
        Some(admin_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "return.approved",
        "return_requests",
        Some(&row.id.to_string()),
        json!({
            "return_number": row.return_number,
            "order_number": row.order_number,
            "refund_id": refund_res.refund.id,
            "refund_status": refund_res.refund.status,
            "restock_items": any_restock,
            "shipping_refund_paise": payload.shipping_refund_paise,
        }),
    )
    .await
    .map_err(db_err)?;
    tx2.commit().await.map_err(db_err)?;

    let cn_note = refund_res
        .credit_note
        .as_ref()
        .map(|c| format!(" Credit Note: {}.", c.credit_note_number))
        .unwrap_or_default();
    notify_order_email_for_user(
        state,
        row.user_id,
        &format!("Rabistha Return Approved: {}", row.return_number),
        &format!(
            "Your return request {} for order {} has been approved and a refund has been initiated via Razorpay.{} Note: {}",
            row.return_number, row.order_number, cn_note, clean_reason
        ),
    )
    .await;

    get_admin_return_detail(state, row.id).await
}
