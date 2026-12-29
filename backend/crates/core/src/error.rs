//! One error type for every feature. Clients get a stable key and turn it into plain words;
//! what really went wrong stays in the server's log.

use std::collections::HashMap;
use std::time::Duration;

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use foundation_proto::common::ErrorBody;
use prost::Message;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Missing, or not theirs to know about.
    #[error("not found")]
    NotFound,
    #[error("forbidden")]
    Forbidden,
    /// No valid access token. The app refreshes it or shows the sign-in screen.
    #[error("signed out")]
    SignedOut,
    /// The request is fine, but not in the current state.
    #[error("conflict: {0}")]
    Conflict(&'static str),
    #[error("invalid: {key}")]
    Invalid {
        key: &'static str,
        field: Option<&'static str>,
    },
    #[error("limited")]
    Limited { retry_after: Duration },
    #[error("too large")]
    TooLarge,
    /// Something the server needs is unreachable. The same request may work in a moment.
    #[error("try again")]
    TryAgain,
    /// The server is intentionally in maintenance mode.
    #[error("maintenance mode")]
    Maintenance(String),
    #[error("internal: {0:#}")]
    Internal(anyhow::Error),
}

impl AppError {
    pub fn invalid(key: &'static str, field: &'static str) -> Self {
        Self::Invalid {
            key,
            field: Some(field),
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::SignedOut => StatusCode::UNAUTHORIZED,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Invalid { .. } => StatusCode::BAD_REQUEST,
            Self::Limited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::TryAgain | Self::Maintenance(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::SignedOut => "signed_out",
            Self::Conflict(key) | Self::Invalid { key, .. } => key,
            Self::Limited { .. } => "limited",
            Self::TooLarge => "too_large",
            Self::TryAgain => "try_again",
            Self::Maintenance(_) => "maintenance_mode",
            Self::Internal(_) => "internal",
        }
    }

    pub fn body(&self) -> ErrorBody {
        let details = match self {
            Self::Invalid { field: Some(field), .. } => HashMap::from([("field".into(), (*field).into())]),
            Self::Limited { retry_after } => {
                HashMap::from([("retry_after_seconds".into(), whole_seconds(*retry_after).to_string())])
            }
            Self::Maintenance(message) if !message.is_empty() => HashMap::from([("message".into(), message.clone())]),
            _ => HashMap::new(),
        };
        ErrorBody {
            key: self.key().into(),
            details,
        }
    }
}

/// Rounded up, so nobody is told to come back too early.
fn whole_seconds(time: Duration) -> u64 {
    time.as_millis().div_ceil(1000).max(1) as u64
}

impl From<anyhow::Error> for AppError {
    fn from(error: anyhow::Error) -> Self {
        Self::Internal(error)
    }
}

impl From<prost::DecodeError> for AppError {
    fn from(_: prost::DecodeError) -> Self {
        Self::Invalid {
            key: "invalid_request",
            field: None,
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => {
                tracing::warn!(%error, "Postgres can't be reached");
                Self::TryAgain
            }
            // Text with a zero byte in it. Sending it again won't help.
            sqlx::Error::Database(refused) if refused.code().as_deref() == Some("22021") => Self::Invalid {
                key: "invalid_request",
                field: None,
            },
            error => Self::Internal(error.into()),
        }
    }
}

impl From<redis::RedisError> for AppError {
    fn from(error: redis::RedisError) -> Self {
        tracing::warn!(%error, "Redis can't be used");
        Self::TryAgain
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Self::Internal(error) = &self {
            tracing::error!(error = format!("{error:#}"), "request failed");
        }
        let content_type = (header::CONTENT_TYPE, HeaderValue::from_static("application/x-protobuf"));
        let mut response = (self.status(), [content_type], self.body().encode_to_vec()).into_response();
        if let Self::Limited { retry_after } = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(whole_seconds(retry_after)));
        }
        response
    }
}
