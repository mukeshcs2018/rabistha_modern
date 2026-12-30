use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

pub const OTP_EXPIRY_MINUTES: i64 = 10;
pub const OTP_RESEND_COOLDOWN_SECONDS: i64 = 60;
pub const OTP_DAILY_CAP_PER_EMAIL: i64 = 10;
pub const OTP_DAILY_CAP_PER_IP: i64 = 25;

#[derive(Clone)]
pub struct OtpService {
    secret: Vec<u8>,
}

impl OtpService {
    #[must_use]
    pub fn new(secret: Vec<u8>) -> Self {
        Self { secret }
    }

    /// Generates a uniform 6-digit OTP code using OS CSPRNG without modulo bias.
    pub fn generate_code() -> Result<String, AppError> {
        let limit: u32 = 4_294_000_000; // Largest multiple of 1_000_000 fitting in u32.
        loop {
            let mut buf = [0_u8; 4];
            getrandom::fill(&mut buf).map_err(|err| {
                tracing::error!(error = %err, "failed to read OS random bytes for OTP");
                AppError::Internal
            })?;
            let val = u32::from_be_bytes(buf);
            if val < limit {
                return Ok(format!("{:06}", val % 1_000_000));
            }
        }
    }

    pub fn hash_code(
        &self,
        email_normalized: &str,
        purpose: &str,
        code: &str,
    ) -> Result<[u8; 32], AppError> {
        let mut mac = HmacSha256::new_from_slice(&self.secret).map_err(|err| {
            tracing::error!(error = %err, "invalid HMAC key length");
            AppError::Internal
        })?;
        mac.update(email_normalized.as_bytes());
        mac.update(b":");
        mac.update(purpose.as_bytes());
        mac.update(b":");
        mac.update(code.as_bytes());
        let tag = mac.finalize().into_bytes();
        let bytes: [u8; 32] = tag.into();
        Ok(bytes)
    }

    pub fn verify_hash(
        &self,
        email_normalized: &str,
        purpose: &str,
        code: &str,
        expected_hash: &[u8],
    ) -> Result<bool, AppError> {
        if expected_hash.len() != 32 {
            return Ok(false);
        }
        let actual = self.hash_code(email_normalized, purpose, code)?;
        Ok(bool::from(actual.ct_eq(expected_hash)))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn generates_six_digits_and_verifies_scoped_hmac() {
        let svc = OtpService::new(b"test_secret_at_least_32_bytes_long_1234".to_vec());
        let code = OtpService::generate_code().unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));

        let hash = svc.hash_code("alice@example.com", "signup", &code).unwrap();
        assert!(
            svc.verify_hash("alice@example.com", "signup", &code, &hash)
                .unwrap()
        );
        assert!(
            !svc.verify_hash("bob@example.com", "signup", &code, &hash)
                .unwrap()
        );
        assert!(
            !svc.verify_hash("alice@example.com", "login", &code, &hash)
                .unwrap()
        );
    }
}
