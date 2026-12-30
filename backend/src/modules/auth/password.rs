use std::sync::{Arc, LazyLock};

use argon2::{Argon2, PasswordHasher, PasswordVerifier, password_hash::phc::PasswordHash};
use tokio::sync::Semaphore;

use crate::error::AppError;

static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"rabistha-dummy-timing-password")
        .map(|h| h.to_string())
        .unwrap_or_else(|_| {
            "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
                .to_owned()
        })
});

#[derive(Clone)]
pub struct PasswordService {
    semaphore: Arc<Semaphore>,
}

impl PasswordService {
    #[must_use]
    pub fn new(max_concurrency: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrency.max(1))),
        }
    }

    pub async fn hash_password(&self, password: String) -> Result<String, AppError> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| AppError::Internal)?;

        tokio::task::spawn_blocking(move || {
            let hash = Argon2::default()
                .hash_password(password.as_bytes())
                .map_err(|err| {
                    tracing::error!(error = %err, "argon2 password hashing failed");
                    AppError::Internal
                })?;
            Ok(hash.to_string())
        })
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "password hashing task panicked or canceled");
            AppError::Internal
        })?
    }

    pub async fn verify_password(
        &self,
        password: String,
        stored_phc: String,
    ) -> Result<bool, AppError> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| AppError::Internal)?;

        tokio::task::spawn_blocking(move || {
            let parsed = PasswordHash::new(&stored_phc).map_err(|err| {
                tracing::error!(error = %err, "stored password hash is malformed");
                AppError::Internal
            })?;
            Ok(Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok())
        })
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "password verification task panicked or canceled");
            AppError::Internal
        })?
    }

    /// Runs constant-cost verification work when an account has no password or does not exist.
    pub async fn verify_dummy(&self, password: String) -> Result<(), AppError> {
        let _ = self.verify_password(password, DUMMY_HASH.clone()).await?;
        Ok(())
    }
}

pub fn validate_password_strength(password: &str, min_len: usize) -> Result<(), AppError> {
    if password.len() < min_len || password.len() > 128 || password.trim().is_empty() {
        return Err(AppError::bad_request(format!(
            "Password must be between {min_len} and 128 characters."
        )));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hashes_and_verifies_password_off_async_thread() {
        let svc = PasswordService::new(2);
        let hash = svc
            .hash_password("LinenDress2026!".to_owned())
            .await
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));

        assert!(
            svc.verify_password("LinenDress2026!".to_owned(), hash.clone())
                .await
                .unwrap()
        );
        assert!(
            !svc.verify_password("WrongPassword!".to_owned(), hash)
                .await
                .unwrap()
        );
        svc.verify_dummy("WrongPassword!".to_owned()).await.unwrap();
    }
}
