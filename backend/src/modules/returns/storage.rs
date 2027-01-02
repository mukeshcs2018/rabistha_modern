use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::FormatItem, macros::format_description};
use url::Url;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

const DATE_FMT: &[FormatItem<'_>] = format_description!("[year][month][day]");
const DATETIME_FMT: &[FormatItem<'_>] =
    format_description!("[year][month][day]T[hour][minute][second]Z");

#[derive(Debug, Clone)]
pub struct PresignedUploadSpec {
    pub upload_url: String,
    pub required_headers: BTreeMap<String, String>,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone)]
pub struct PrivateObjectBytes {
    pub bytes: Vec<u8>,
    pub content_type: String,
}

#[async_trait]
pub trait PrivateMediaStorage: Send + Sync {
    fn mode(&self) -> &'static str;
    fn supports_presigned_upload(&self) -> bool;

    async fn create_presigned_upload(
        &self,
        key: &str,
        content_type: &str,
        content_length: u64,
        expires_secs: u64,
    ) -> Result<PresignedUploadSpec, AppError>;

    async fn verify_uploaded_object(
        &self,
        key: &str,
        expected_content_type: &str,
        max_bytes: u64,
    ) -> Result<u64, AppError>;

    async fn put_local_object(&self, key: &str, bytes: &[u8]) -> Result<(), AppError>;

    async fn read_object(
        &self,
        key: &str,
        expected_content_type: &str,
    ) -> Result<PrivateObjectBytes, AppError>;

    fn create_signed_read_url(
        &self,
        key: &str,
        expires_secs: u64,
    ) -> Result<Option<String>, AppError>;
}

fn safe_relative_key(key: &str) -> Result<String, AppError> {
    let clean = key.trim().trim_start_matches('/');
    if clean.is_empty()
        || clean.contains("..")
        || clean.contains('\\')
        || clean
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::bad_request("Invalid private object storage key."));
    }
    Ok(clean.to_owned())
}

fn join_safe_local_path(root: &Path, key: &str) -> Result<PathBuf, AppError> {
    let clean = safe_relative_key(key)?;
    let mut full = root.to_path_buf();
    for segment in clean.split('/') {
        full.push(segment);
    }
    Ok(full)
}

pub struct LocalPrivateMediaStorage {
    root: PathBuf,
}

impl LocalPrivateMediaStorage {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
}

#[async_trait]
impl PrivateMediaStorage for LocalPrivateMediaStorage {
    fn mode(&self) -> &'static str {
        "local"
    }

    fn supports_presigned_upload(&self) -> bool {
        false
    }

    async fn create_presigned_upload(
        &self,
        _key: &str,
        _content_type: &str,
        _content_length: u64,
        _expires_secs: u64,
    ) -> Result<PresignedUploadSpec, AppError> {
        Err(AppError::bad_request(
            "Direct R2 presigned uploads are not enabled in local development mode.",
        ))
    }

    async fn verify_uploaded_object(
        &self,
        key: &str,
        _expected_content_type: &str,
        max_bytes: u64,
    ) -> Result<u64, AppError> {
        let path = join_safe_local_path(&self.root, key)?;
        let meta = tokio::fs::metadata(&path).await.map_err(|_| {
            AppError::not_found("Private photo upload was not found in local storage.")
        })?;
        let len = meta.len();
        if len == 0 || len > max_bytes {
            return Err(AppError::bad_request(
                "Uploaded private photo exceeds allowed byte limit.",
            ));
        }
        Ok(len)
    }

    async fn put_local_object(&self, key: &str, bytes: &[u8]) -> Result<(), AppError> {
        let path = join_safe_local_path(&self.root, key)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|err| {
                tracing::error!(error = %err, "failed to create private media directory");
                AppError::Internal
            })?;
        }
        let tmp = path.with_extension("tmp");
        tokio::fs::write(&tmp, bytes).await.map_err(|err| {
            tracing::error!(error = %err, "failed writing private media tmp file");
            AppError::Internal
        })?;
        tokio::fs::rename(&tmp, &path).await.map_err(|err| {
            tracing::error!(error = %err, "failed renaming private media file");
            AppError::Internal
        })?;
        Ok(())
    }

    async fn read_object(
        &self,
        key: &str,
        expected_content_type: &str,
    ) -> Result<PrivateObjectBytes, AppError> {
        let path = join_safe_local_path(&self.root, key)?;
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| AppError::not_found("Private photo not found."))?;
        Ok(PrivateObjectBytes {
            bytes,
            content_type: expected_content_type.to_owned(),
        })
    }

    fn create_signed_read_url(
        &self,
        _key: &str,
        _expires_secs: u64,
    ) -> Result<Option<String>, AppError> {
        Ok(None)
    }
}

pub struct R2PrivateMediaStorage {
    client: reqwest::Client,
    endpoint: String,
    bucket: String,
    access_key_id: String,
    secret_access_key: String,
}

impl R2PrivateMediaStorage {
    pub fn new(
        endpoint: String,
        bucket: String,
        access_key_id: String,
        secret_access_key: String,
    ) -> Result<Self, AppError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "failed to initialize Cloudflare R2 HTTP client");
                AppError::Internal
            })?;
        Ok(Self {
            client,
            endpoint: endpoint.trim_end_matches('/').to_owned(),
            bucket,
            access_key_id,
            secret_access_key,
        })
    }
}

fn uri_encode(input: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved || (!encode_slash && *byte == b'/') {
            out.push(*byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<Vec<u8>, AppError> {
    let mut mac = HmacSha256::new_from_slice(key).map_err(|err| {
        tracing::error!(error = %err, "invalid HMAC key in R2 signer");
        AppError::Internal
    })?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

#[allow(clippy::too_many_arguments)]
pub fn presign_s3_url(
    method: &str,
    endpoint: &str,
    bucket: &str,
    key: &str,
    access_key_id: &str,
    secret_access_key: &str,
    signed_extra_headers: &BTreeMap<String, String>,
    expires_secs: u64,
    now: OffsetDateTime,
) -> Result<String, AppError> {
    let clean_key = safe_relative_key(key)?;
    let parsed = Url::parse(endpoint).map_err(|_| AppError::Internal)?;
    let host = parsed.host_str().ok_or(AppError::Internal)?;
    let host_header = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };

    let base_prefix = parsed.path().trim_end_matches('/');
    let raw_uri_path = format!("{base_prefix}/{bucket}/{clean_key}");
    let canonical_uri = uri_encode(&raw_uri_path, false);

    let utc_now = now.to_offset(time::UtcOffset::UTC);
    let date_stamp = utc_now.format(DATE_FMT).map_err(|_| AppError::Internal)?;
    let amz_date = utc_now
        .format(DATETIME_FMT)
        .map_err(|_| AppError::Internal)?;
    let credential_scope = format!("{date_stamp}/auto/s3/aws4_request");
    let credential = format!("{access_key_id}/{credential_scope}");

    let mut headers_map: BTreeMap<String, String> = BTreeMap::new();
    headers_map.insert("host".to_owned(), host_header);
    for (k, v) in signed_extra_headers {
        headers_map.insert(k.to_ascii_lowercase(), v.trim().to_owned());
    }

    let signed_headers = headers_map.keys().cloned().collect::<Vec<_>>().join(";");
    let mut canonical_headers = String::new();
    for (k, v) in &headers_map {
        let _ = writeln!(canonical_headers, "{k}:{v}");
    }

    let mut query_params = BTreeMap::new();
    query_params.insert("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned());
    query_params.insert("X-Amz-Credential", credential);
    query_params.insert("X-Amz-Date", amz_date.clone());
    query_params.insert("X-Amz-Expires", expires_secs.clamp(60, 3600).to_string());
    query_params.insert("X-Amz-SignedHeaders", signed_headers);

    let canonical_query = query_params
        .iter()
        .map(|(k, v)| format!("{}={}", uri_encode(k, true), uri_encode(v, true)))
        .collect::<Vec<_>>()
        .join("&");

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{}\nUNSIGNED-PAYLOAD",
        query_params["X-Amz-SignedHeaders"]
    );
    let canonical_hash = hex::encode(Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign =
        format!("AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{canonical_hash}");

    let k_date = hmac_sha256(
        format!("AWS4{secret_access_key}").as_bytes(),
        date_stamp.as_bytes(),
    )?;
    let k_region = hmac_sha256(&k_date, b"auto")?;
    let k_service = hmac_sha256(&k_region, b"s3")?;
    let k_signing = hmac_sha256(&k_service, b"aws4_request")?;
    let sig_bytes = hmac_sha256(&k_signing, string_to_sign.as_bytes())?;
    let signature = hex::encode(sig_bytes);

    let origin = endpoint.trim_end_matches('/');
    let base_without_path = format!("{}://{}", parsed.scheme(), headers_map["host"]);
    let url_base = if origin.starts_with(&base_without_path) {
        base_without_path
    } else {
        origin.to_owned()
    };

    Ok(format!(
        "{url_base}{canonical_uri}?{canonical_query}&X-Amz-Signature={signature}"
    ))
}

#[async_trait]
impl PrivateMediaStorage for R2PrivateMediaStorage {
    fn mode(&self) -> &'static str {
        "r2"
    }

    fn supports_presigned_upload(&self) -> bool {
        true
    }

    async fn create_presigned_upload(
        &self,
        key: &str,
        content_type: &str,
        content_length: u64,
        expires_secs: u64,
    ) -> Result<PresignedUploadSpec, AppError> {
        let mut signed_headers = BTreeMap::new();
        signed_headers.insert("content-type".to_owned(), content_type.to_owned());
        signed_headers.insert("content-length".to_owned(), content_length.to_string());

        let bounded_expires = expires_secs.clamp(60, 900);
        let upload_url = presign_s3_url(
            "PUT",
            &self.endpoint,
            &self.bucket,
            key,
            &self.access_key_id,
            &self.secret_access_key,
            &signed_headers,
            bounded_expires,
            OffsetDateTime::now_utc(),
        )?;

        let mut required_headers = BTreeMap::new();
        required_headers.insert("Content-Type".to_owned(), content_type.to_owned());
        required_headers.insert("Content-Length".to_owned(), content_length.to_string());

        Ok(PresignedUploadSpec {
            upload_url,
            required_headers,
            expires_in_secs: bounded_expires,
        })
    }

    async fn verify_uploaded_object(
        &self,
        key: &str,
        expected_content_type: &str,
        max_bytes: u64,
    ) -> Result<u64, AppError> {
        let url = presign_s3_url(
            "HEAD",
            &self.endpoint,
            &self.bucket,
            key,
            &self.access_key_id,
            &self.secret_access_key,
            &BTreeMap::new(),
            120,
            OffsetDateTime::now_utc(),
        )?;

        let resp = self.client.head(&url).send().await.map_err(|err| {
            tracing::error!(error = %err, "Cloudflare R2 HEAD object verification failed");
            AppError::ServiceUnavailable {
                message: "Unable to verify uploaded photo against private storage.".to_owned(),
            }
        })?;
        if !resp.status().is_success() {
            return Err(AppError::bad_request(
                "Uploaded evidence photo could not be found in private storage.",
            ));
        }
        let content_len = resp.content_length().unwrap_or(0);
        if content_len == 0 || content_len > max_bytes {
            return Err(AppError::bad_request(
                "Uploaded evidence photo size is invalid or exceeds limit.",
            ));
        }
        if let Some(actual_ct) = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            let clean_actual = actual_ct.split(';').next().unwrap_or("").trim();
            if !clean_actual.eq_ignore_ascii_case(expected_content_type) {
                return Err(AppError::bad_request(
                    "Uploaded evidence photo Content-Type does not match signed upload.",
                ));
            }
        }
        Ok(content_len)
    }

    async fn put_local_object(&self, _key: &str, _bytes: &[u8]) -> Result<(), AppError> {
        Err(AppError::bad_request(
            "Direct multipart local write is disabled when Cloudflare R2 presigned uploads are active.",
        ))
    }

    async fn read_object(
        &self,
        key: &str,
        expected_content_type: &str,
    ) -> Result<PrivateObjectBytes, AppError> {
        let url = presign_s3_url(
            "GET",
            &self.endpoint,
            &self.bucket,
            key,
            &self.access_key_id,
            &self.secret_access_key,
            &BTreeMap::new(),
            120,
            OffsetDateTime::now_utc(),
        )?;
        let resp = self.client.get(&url).send().await.map_err(|err| {
            tracing::error!(error = %err, "Cloudflare R2 GET private photo failed");
            AppError::ServiceUnavailable {
                message: "Unable to load private return photo from storage.".to_owned(),
            }
        })?;
        if !resp.status().is_success() {
            return Err(AppError::not_found("Private photo not found."));
        }
        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or(expected_content_type)
            .to_owned();
        let bytes = resp.bytes().await.map_err(|_| AppError::Internal)?.to_vec();
        Ok(PrivateObjectBytes {
            bytes,
            content_type: ct,
        })
    }

    fn create_signed_read_url(
        &self,
        key: &str,
        expires_secs: u64,
    ) -> Result<Option<String>, AppError> {
        let url = presign_s3_url(
            "GET",
            &self.endpoint,
            &self.bucket,
            key,
            &self.access_key_id,
            &self.secret_access_key,
            &BTreeMap::new(),
            expires_secs.clamp(60, 600),
            OffsetDateTime::now_utc(),
        )?;
        Ok(Some(url))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn presigns_r2_put_with_signed_content_type_and_length() {
        let mut extra = BTreeMap::new();
        extra.insert("content-type".to_owned(), "image/webp".to_owned());
        extra.insert("content-length".to_owned(), "24576".to_owned());

        let url = presign_s3_url(
            "PUT",
            "https://acc123.r2.cloudflarestorage.com",
            "rabistha-private",
            "returns/order-1/photo-1.webp",
            "AKIA_TEST_KEY",
            "SECRET_TEST_KEY",
            &extra,
            600,
            datetime!(2027 - 01 - 02 10:00:00 UTC),
        )
        .unwrap();

        assert!(url.starts_with(
            "https://acc123.r2.cloudflarestorage.com/rabistha-private/returns/order-1/photo-1.webp?"
        ));
        assert!(url.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
        assert!(
            url.contains("X-Amz-Credential=AKIA_TEST_KEY%2F20270102%2Fauto%2Fs3%2Faws4_request")
        );
        assert!(url.contains("X-Amz-Date=20270102T100000Z"));
        assert!(url.contains("X-Amz-Expires=600"));
        assert!(url.contains("X-Amz-SignedHeaders=content-length%3Bcontent-type%3Bhost"));
        assert!(url.contains("X-Amz-Signature="));
        let sig = url.split("X-Amz-Signature=").nth(1).unwrap();
        assert_eq!(sig.len(), 64);
        assert!(sig.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn safe_relative_key_rejects_traversal() {
        assert!(safe_relative_key("../secret.txt").is_err());
        assert!(safe_relative_key("returns/../../etc/passwd").is_err());
        assert!(safe_relative_key("returns\\a.webp").is_err());
        assert!(safe_relative_key("returns/user-1/photo.webp").is_ok());
    }
}
