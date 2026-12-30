use async_trait::async_trait;

use crate::error::AppError;

#[derive(Clone, Debug)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub text_body: String,
}

#[async_trait]
pub trait EmailSender: Send + Sync {
    async fn send(&self, message: EmailMessage) -> Result<(), AppError>;
}

/// Development-only sink so OTP flows work locally without AWS SES keys.
pub struct DevLogEmailSender;

#[async_trait]
impl EmailSender for DevLogEmailSender {
    async fn send(&self, message: EmailMessage) -> Result<(), AppError> {
        // Printed only to local dev stderr; never invoked in staging/production and never logged via tracing JSON.
        eprintln!(
            "[DEV EMAIL] to={} subject=\"{}\" body=\"{}\"",
            message.to, message.subject, message.text_body
        );
        Ok(())
    }
}

/// Fail-closed sender for staging/production until AWS SES is wired.
pub struct UnconfiguredEmailSender;

#[async_trait]
impl EmailSender for UnconfiguredEmailSender {
    async fn send(&self, _message: EmailMessage) -> Result<(), AppError> {
        tracing::error!("email delivery attempted while SES is unconfigured");
        Err(AppError::service_unavailable(
            "Email delivery is not configured.",
        ))
    }
}
