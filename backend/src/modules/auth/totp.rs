use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, Generate, Key, KeyInit},
};
use totp_rs::{Algorithm, Builder, Secret};
use zeroize::Zeroizing;

use crate::error::AppError;

const NONCE_LEN: usize = 12;

#[derive(Clone)]
pub struct TotpService {
    encryption_key: [u8; 32],
}

impl TotpService {
    #[must_use]
    pub fn new(encryption_key: [u8; 32]) -> Self {
        Self { encryption_key }
    }

    pub fn generate_for_admin(
        &self,
        email: &str,
    ) -> Result<(Vec<u8>, String, Zeroizing<String>), AppError> {
        let secret = Secret::generate();
        let base32_secret = Zeroizing::new(secret.to_base32());
        let raw_secret = Zeroizing::new(secret.as_bytes().to_vec());

        let totp = Builder::new()
            .with_algorithm(Algorithm::SHA1)
            .with_digits(6)
            .with_skew(1)
            .with_step_duration(30)
            .with_secret(secret)
            .with_account_name(email.to_owned())
            .with_issuer(Some("Rabistha".to_owned()))
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "failed to construct TOTP configuration");
                AppError::Internal
            })?;

        let otpauth_url = totp.to_url().map_err(|err| {
            tracing::error!(error = %err, "failed to encode TOTP otpauth URL");
            AppError::Internal
        })?;

        let encrypted = self.encrypt_secret(&raw_secret)?;
        Ok((encrypted, otpauth_url, base32_secret))
    }

    pub fn verify_encrypted(
        &self,
        email: &str,
        encrypted_blob: &[u8],
        code: &str,
    ) -> Result<bool, AppError> {
        let trimmed = code.trim();
        if trimmed.len() != 6 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(false);
        }

        let raw_secret = self.decrypt_secret(encrypted_blob)?;
        let totp = Builder::new()
            .with_algorithm(Algorithm::SHA1)
            .with_digits(6)
            .with_skew(1)
            .with_step_duration(30)
            .with_secret(raw_secret.to_vec())
            .with_account_name(email.to_owned())
            .with_issuer(Some("Rabistha".to_owned()))
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "failed to build TOTP verifier");
                AppError::Internal
            })?;

        Ok(totp.check_current(trimmed).is_some())
    }

    fn encrypt_secret(&self, plaintext: &[u8]) -> Result<Vec<u8>, AppError> {
        let key = Key::<ChaCha20Poly1305>::from(self.encryption_key);
        let cipher = ChaCha20Poly1305::new(&key);
        let nonce = Nonce::generate();
        let ciphertext = cipher.encrypt(&nonce, plaintext).map_err(|err| {
            tracing::error!(error = %err, "failed to encrypt TOTP secret");
            AppError::Internal
        })?;

        let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        out.extend_from_slice(nonce.as_slice());
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    fn decrypt_secret(&self, blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, AppError> {
        if blob.len() <= NONCE_LEN {
            return Err(AppError::Internal);
        }
        let (nonce_bytes, ciphertext) = blob.split_at(NONCE_LEN);
        let nonce_arr: [u8; NONCE_LEN] = nonce_bytes.try_into().map_err(|_| AppError::Internal)?;
        let nonce = Nonce::from(nonce_arr);
        let key = Key::<ChaCha20Poly1305>::from(self.encryption_key);
        let cipher = ChaCha20Poly1305::new(&key);

        let plaintext = cipher.decrypt(&nonce, ciphertext).map_err(|err| {
            tracing::error!(error = %err, "failed to decrypt TOTP secret");
            AppError::Internal
        })?;
        Ok(Zeroizing::new(plaintext))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use totp_rs::Totp;

    use super::*;

    #[test]
    fn generates_encrypts_decrypts_and_verifies_totp() {
        let svc = TotpService::new([0x24_u8; 32]);
        let (encrypted, url, base32) = svc.generate_for_admin("admin@rabistha.com").unwrap();
        assert!(url.starts_with("otpauth://totp/"));
        assert!(!base32.is_empty());

        let totp = Totp::from_url(&url).unwrap();
        let valid_code = totp.generate_current().to_string();

        assert!(
            svc.verify_encrypted("admin@rabistha.com", &encrypted, &valid_code)
                .unwrap()
        );
        assert!(
            !svc.verify_encrypted("admin@rabistha.com", &encrypted, "000000")
                .unwrap()
        );
        assert!(
            !svc.verify_encrypted("admin@rabistha.com", &encrypted, "bad")
                .unwrap()
        );
    }
}
