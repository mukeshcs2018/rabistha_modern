use apalis::prelude::TaskSink;
use ipnet::IpNet;
use serde_json::json;
use tokio::fs;
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorFields},
    jobs::{ProcessProductMediaJob, build_media_storage},
    middleware::RequestMeta,
    modules::{
        auth::repo as auth_repo,
        media::{
            dto::{
                DeleteProductMediaResponse, MediaStatusDto, ProductMediaDto,
                ProductMediaListResponse, ProductMediaResponse, PublicMediaDto,
                ReorderProductMediaPayload, UpdateProductMediaPayload, media_public_url,
            },
            repo,
            vips_proc::{
                AllowedImageMime, image_job_semaphore, probe_image_dimensions,
                process_and_write_derivatives, remove_media_files_best_effort, staging_file_path,
            },
        },
    },
    state::AppState,
};

#[derive(Debug, Clone)]
pub struct StagedMediaUpload {
    pub bytes: Vec<u8>,
    pub color_name: Option<String>,
    pub alt_text: String,
    pub is_primary: bool,
    pub sort_order: i32,
}

fn db_err(err: sqlx::Error) -> AppError {
    tracing::error!(error = %err, "media database operation failed");
    AppError::Internal
}

fn push_err(fields: &mut ErrorFields, field: &str, msg: &str) {
    fields
        .entry(field.to_owned())
        .or_default()
        .push(msg.to_owned());
}

fn map_row_to_dto(row: repo::ProductMediaRow) -> Result<ProductMediaDto, AppError> {
    let status = MediaStatusDto::from_db_str(&row.status).ok_or(AppError::Internal)?;
    Ok(ProductMediaDto {
        id: row.id,
        product_id: row.product_id,
        color_name: row.color_name,
        status,
        error_message: row.error_message,
        alt_text: row.alt_text,
        is_primary: row.is_primary,
        sort_order: row.sort_order,
        original_mime: row.original_mime,
        width: row.width,
        height: row.height,
        sm_url: row.sm_path.as_deref().map(media_public_url),
        md_url: row.md_path.as_deref().map(media_public_url),
        lg_url: row.lg_path.as_deref().map(media_public_url),
        og_url: row.og_path.as_deref().map(media_public_url),
        lg_bytes: row.lg_bytes,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

#[must_use]
pub fn map_ready_row_to_public(row: repo::ReadyMediaRow) -> Option<PublicMediaDto> {
    let (Some(width), Some(height), Some(sm), Some(md), Some(lg), Some(og)) = (
        row.width,
        row.height,
        row.sm_path,
        row.md_path,
        row.lg_path,
        row.og_path,
    ) else {
        return None;
    };

    Some(PublicMediaDto {
        id: row.id,
        color_name: row.color_name,
        alt_text: row.alt_text,
        is_primary: row.is_primary,
        sort_order: row.sort_order,
        width,
        height,
        sm_url: media_public_url(&sm),
        md_url: media_public_url(&md),
        lg_url: media_public_url(&lg),
        og_url: media_public_url(&og),
    })
}

#[must_use]
pub fn pick_preferred_product_media(
    media_list: &[PublicMediaDto],
    preferred_color: Option<&str>,
) -> Option<PublicMediaDto> {
    if let Some(color) = preferred_color
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && let Some(matched) = media_list.iter().find(|item| {
            item.color_name
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(color))
        })
    {
        return Some(matched.clone());
    }

    media_list
        .iter()
        .find(|item| item.color_name.is_none())
        .or_else(|| media_list.first())
        .cloned()
}

fn validate_metadata(
    color_name: Option<String>,
    alt_text: &str,
) -> Result<(Option<String>, String), AppError> {
    let mut fields = ErrorFields::new();
    let clean_color = match color_name {
        Some(raw) => {
            let trimmed = raw.trim().to_owned();
            if trimmed.is_empty() {
                None
            } else {
                if trimmed.chars().count() > 60 {
                    push_err(&mut fields, "color_name", "must be 60 characters or fewer");
                }
                Some(trimmed)
            }
        }
        None => None,
    };

    let clean_alt = alt_text.trim().to_owned();
    if clean_alt.chars().count() > 220 {
        push_err(&mut fields, "alt_text", "must be 220 characters or fewer");
    }

    if !fields.is_empty() {
        return Err(AppError::validation(
            "Media metadata validation failed.",
            fields,
        ));
    }

    Ok((clean_color, clean_alt))
}

pub async fn enqueue_product_media_upload(
    state: &AppState,
    actor_id: Uuid,
    product_id: Uuid,
    upload: StagedMediaUpload,
    meta: RequestMeta,
) -> Result<ProductMediaResponse, AppError> {
    if !repo::product_exists(&state.db, product_id)
        .await
        .map_err(db_err)?
    {
        return Err(AppError::not_found("Product not found."));
    }

    let (color_name, alt_text) = validate_metadata(upload.color_name, &upload.alt_text)?;
    if upload.bytes.is_empty() {
        let mut fields = ErrorFields::new();
        push_err(&mut fields, "file", "image file must not be empty");
        return Err(AppError::validation("Upload validation failed.", fields));
    }

    let mime = AllowedImageMime::sniff_from_bytes(&upload.bytes).ok_or_else(|| {
        let mut fields = ErrorFields::new();
        push_err(
            &mut fields,
            "file",
            "only valid JPEG, PNG, or WebP images are supported",
        );
        AppError::validation("Unsupported image format.", fields)
    })?;

    let bytes_for_probe = upload.bytes.clone();
    let max_pixels = state.config.media_max_pixels;
    let probe_res = tokio::task::spawn_blocking(move || {
        probe_image_dimensions(&bytes_for_probe, mime, max_pixels)
    })
    .await
    .map_err(|_| AppError::Internal)?;
    if let Err(reason) = probe_res {
        let mut fields = ErrorFields::new();
        push_err(&mut fields, "file", &reason);
        return Err(AppError::validation("Invalid image contents.", fields));
    }

    let media_id = Uuid::new_v4();
    let staging_path = staging_file_path(&state.config.media_root, media_id);
    if let Some(parent) = staging_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|_| AppError::Internal)?;
    }
    fs::write(&staging_path, &upload.bytes)
        .await
        .map_err(|_| AppError::Internal)?;

    let mut tx = state.db.begin().await.map_err(db_err)?;
    if upload.is_primary {
        repo::clear_primary_for_product_color_tx(&mut tx, product_id, color_name.as_deref())
            .await
            .map_err(db_err)?;
    }
    let row = repo::insert_processing_media_tx(
        &mut tx,
        media_id,
        product_id,
        color_name.as_deref(),
        &alt_text,
        upload.is_primary,
        upload.sort_order,
        mime.as_mime_str(),
        actor_id,
    )
    .await
    .map_err(db_err)?;

    let media_id_str = media_id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.product_media_uploaded",
        "product_media",
        Some(&media_id_str),
        json!({
            "product_id": product_id,
            "mime": mime.as_mime_str(),
            "color_name": color_name,
            "is_primary": upload.is_primary
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let mut storage = build_media_storage(&state.db);
    if let Err(err) = storage.push(ProcessProductMediaJob { media_id }).await {
        tracing::error!(media_id = %media_id, error = %err, "failed to enqueue media processing job");
        let _ = fs::remove_file(&staging_path).await;
        let _ = repo::mark_media_failed(
            &state.db,
            media_id,
            "Failed to schedule background image job.",
        )
        .await;
        return Err(AppError::Internal);
    }

    Ok(ProductMediaResponse {
        media: map_row_to_dto(row)?,
    })
}

pub async fn process_media_job(state: &AppState, media_id: Uuid) -> Result<(), AppError> {
    let _permit = image_job_semaphore()
        .acquire()
        .await
        .map_err(|_| AppError::Internal)?;

    let Some(row) = repo::get_media_by_id(&state.db, media_id)
        .await
        .map_err(db_err)?
    else {
        let staging = staging_file_path(&state.config.media_root, media_id);
        let _ = fs::remove_file(staging).await;
        return Ok(());
    };

    if row.status == "ready" || row.status == "failed" {
        let staging = staging_file_path(&state.config.media_root, media_id);
        let _ = fs::remove_file(staging).await;
        return Ok(());
    }

    let staging = staging_file_path(&state.config.media_root, media_id);
    let raw_bytes = match fs::read(&staging).await {
        Ok(b) => b,
        Err(err) => {
            let msg = format!("Staging source missing or unreadable: {err}");
            let _ = repo::mark_media_failed(&state.db, media_id, &msg).await;
            return Ok(());
        }
    };

    let Some(mime) = AllowedImageMime::sniff_from_bytes(&raw_bytes) else {
        let _ = fs::remove_file(&staging).await;
        let _ =
            repo::mark_media_failed(&state.db, media_id, "Unsupported image file contents.").await;
        return Ok(());
    };

    let media_root = state.config.media_root.clone();
    let max_pixels = state.config.media_max_pixels;
    let stem_prefix = format!("{}_{}", media_id, Uuid::new_v4().simple());

    let processed = tokio::task::spawn_blocking(move || {
        process_and_write_derivatives(&raw_bytes, mime, max_pixels, &media_root, &stem_prefix)
    })
    .await
    .map_err(|_| AppError::Internal)?;

    let _ = fs::remove_file(&staging).await;

    match processed {
        Ok(out) => {
            repo::mark_media_ready(
                &state.db,
                media_id,
                out.width,
                out.height,
                &out.sm_rel_path,
                &out.md_rel_path,
                &out.lg_rel_path,
                &out.og_rel_path,
                out.lg_bytes,
            )
            .await
            .map_err(db_err)?;
        }
        Err(err) => {
            tracing::warn!(media_id = %media_id, reason = %err, "media image encoding failed");
            let truncated: String = err.chars().take(240).collect();
            let _ = repo::mark_media_failed(&state.db, media_id, &truncated)
                .await
                .map_err(db_err)?;
        }
    }

    Ok(())
}

pub async fn update_product_media(
    state: &AppState,
    actor_id: Uuid,
    media_id: Uuid,
    payload: UpdateProductMediaPayload,
    meta: RequestMeta,
) -> Result<ProductMediaResponse, AppError> {
    let existing = repo::get_media_by_id(&state.db, media_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Media item not found."))?;

    let candidate_color = match payload.color_name {
        Some(raw) => Some(raw),
        None => existing.color_name.clone(),
    };
    let candidate_alt = payload
        .alt_text
        .unwrap_or_else(|| existing.alt_text.clone());
    let (color_name, alt_text) = validate_metadata(candidate_color, &candidate_alt)?;

    let is_primary = payload.is_primary.unwrap_or(existing.is_primary);
    let sort_order = payload.sort_order.unwrap_or(existing.sort_order);

    let mut tx = state.db.begin().await.map_err(db_err)?;
    if is_primary {
        repo::clear_primary_for_product_color_tx(
            &mut tx,
            existing.product_id,
            color_name.as_deref(),
        )
        .await
        .map_err(db_err)?;
    }
    let updated = repo::update_media_tx(
        &mut tx,
        media_id,
        color_name.as_deref(),
        &alt_text,
        is_primary,
        sort_order,
    )
    .await
    .map_err(db_err)?;

    let media_id_str = media_id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.product_media_updated",
        "product_media",
        Some(&media_id_str),
        json!({
            "product_id": existing.product_id,
            "color_name": color_name,
            "is_primary": is_primary,
            "sort_order": sort_order
        }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok(ProductMediaResponse {
        media: map_row_to_dto(updated)?,
    })
}

pub async fn reorder_product_media(
    state: &AppState,
    actor_id: Uuid,
    product_id: Uuid,
    payload: ReorderProductMediaPayload,
    meta: RequestMeta,
) -> Result<ProductMediaListResponse, AppError> {
    if !repo::product_exists(&state.db, product_id)
        .await
        .map_err(db_err)?
    {
        return Err(AppError::not_found("Product not found."));
    }

    let mut tx = state.db.begin().await.map_err(db_err)?;
    for (idx, media_id) in payload.ordered_ids.iter().enumerate() {
        let sort_order = i32::try_from(idx).unwrap_or(i32::MAX);
        repo::update_sort_order_tx(&mut tx, product_id, *media_id, sort_order)
            .await
            .map_err(db_err)?;
    }

    let product_id_str = product_id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.product_media_reordered",
        "product",
        Some(&product_id_str),
        json!({ "count": payload.ordered_ids.len() }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let rows = repo::list_media_for_product(&state.db, product_id)
        .await
        .map_err(db_err)?;
    let media = rows
        .into_iter()
        .map(map_row_to_dto)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ProductMediaListResponse { media })
}

pub async fn delete_product_media(
    state: &AppState,
    actor_id: Uuid,
    media_id: Uuid,
    meta: RequestMeta,
) -> Result<DeleteProductMediaResponse, AppError> {
    let mut tx = state.db.begin().await.map_err(db_err)?;
    let deleted = repo::delete_media_tx(&mut tx, media_id)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("Media item not found."))?;

    let media_id_str = media_id.to_string();
    auth_repo::insert_audit_log(
        &mut *tx,
        Some(actor_id),
        meta.client_ip.map(IpNet::from),
        meta.request_id.as_deref(),
        "admin.product_media_deleted",
        "product_media",
        Some(&media_id_str),
        json!({ "product_id": deleted.product_id }),
    )
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    let rels = [
        deleted.sm_path,
        deleted.md_path,
        deleted.lg_path,
        deleted.og_path,
    ];
    let root = state.config.media_root.clone();
    let _ =
        tokio::task::spawn_blocking(move || remove_media_files_best_effort(&root, media_id, &rels))
            .await;

    Ok(DeleteProductMediaResponse {
        deleted_id: media_id,
    })
}

pub async fn list_admin_product_media(
    state: &AppState,
    product_id: Uuid,
) -> Result<Vec<ProductMediaDto>, AppError> {
    let rows = repo::list_media_for_product(&state.db, product_id)
        .await
        .map_err(db_err)?;
    rows.into_iter().map(map_row_to_dto).collect()
}
