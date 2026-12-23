//! Structured application errors returned by shared services.

use chipacabra_core::config::ProfileError;
use chipacabra_core::providers::ProviderError;
use thiserror::Error;

/// Error type shared by application services.
#[derive(Debug, Error)]
pub enum AppError {
    /// A general failure with a stable short code and user-facing message.
    #[error("{message}")]
    Message {
        /// Stable machine-readable code.
        code: &'static str,
        /// Human-readable explanation.
        message: String,
    },
    /// The operation was cancelled by the user.
    #[error("cancelled")]
    Cancelled,
    /// The profile could not be loaded or saved.
    #[error(transparent)]
    Profile(#[from] ProfileError),
    /// A provider operation failed.
    #[error(transparent)]
    Provider(#[from] ProviderError),
    /// A filesystem operation failed.
    #[error("{context}: {source}")]
    Io {
        /// What failed.
        context: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Serialization failed.
    #[error("{0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience result alias for application services.
pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    /// Builds a coded message error.
    pub fn message(code: &'static str, message: impl Into<String>) -> Self {
        Self::Message {
            code,
            message: message.into(),
        }
    }

    /// Builds an error from an arbitrary message with the generic code.
    pub fn other(message: impl Into<String>) -> Self {
        Self::message("error", message)
    }

    /// Stable error code for machine-readable callers.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Message { code, .. } => code,
            Self::Cancelled => "cancelled",
            Self::Profile(_) => "profile",
            Self::Provider(error) => provider_code(error),
            Self::Io { .. } => "io",
            Self::Json(_) => "json",
        }
    }
}

/// Stable code for a provider error.
fn provider_code(error: &ProviderError) -> &'static str {
    match error {
        ProviderError::Unavailable(_) => "provider.unavailable",
        ProviderError::Timeout => "provider.timeout",
        ProviderError::Cancelled => "cancelled",
        ProviderError::CommandFailed { .. } => "provider.commandFailed",
        ProviderError::ChecksumMismatch { .. } => "provider.checksumMismatch",
        ProviderError::Unverified { .. } => "provider.unverified",
        ProviderError::Unsupported => "provider.unsupported",
        ProviderError::Unauthorized(_) => "provider.unauthorized",
        ProviderError::RateLimited(_) => "provider.rateLimited",
        ProviderError::NotFound(_) => "provider.notFound",
        ProviderError::NoRelease(_) => "provider.noRelease",
        ProviderError::PublisherChanged { .. } => "provider.publisherChanged",
        ProviderError::WeakerEvidence { .. } => "provider.weakerEvidence",
    }
}

impl From<String> for AppError {
    fn from(message: String) -> Self {
        Self::other(message)
    }
}

impl From<&str> for AppError {
    fn from(message: &str) -> Self {
        Self::other(message)
    }
}
