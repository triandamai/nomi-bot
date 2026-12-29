use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoreError {
    #[error("{reason}")]
    Validation {
        field: Option<String>,
        reason: String,
    },
    #[error("{reason}")]
    NotFound {
        entity: String,
        id: String,
        reason: String,
    },
    #[error("{reason}")]
    PermissionDenied { reason: String },
    #[error("{reason}")]
    Conflict {
        reason: String,
        current_revision: Option<u64>,
    },
    #[error("{reason}")]
    RateLimited {
        reason: String,
        retry_after_secs: Option<u64>,
    },
    #[error("{reason}")]
    Transport { reason: String, retryable: bool },
    #[error("{reason}")]
    Runtime { reason: String, retryable: bool },
    #[error("{reason}")]
    Lifecycle { reason: String },
    #[error("{reason}")]
    PluginError { plugin_id: String, reason: String },
}

impl CoreError {
    pub fn validation(field: Option<&str>, reason: impl Into<String>) -> Self {
        Self::Validation {
            field: field.map(str::to_owned),
            reason: reason.into(),
        }
    }

    pub fn not_found(
        entity: impl Into<String>,
        id: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self::NotFound {
            entity: entity.into(),
            id: id.into(),
            reason: reason.into(),
        }
    }

    pub fn permission_denied(reason: impl Into<String>) -> Self {
        Self::PermissionDenied {
            reason: reason.into(),
        }
    }

    pub fn conflict(reason: impl Into<String>, current_revision: Option<u64>) -> Self {
        Self::Conflict {
            reason: reason.into(),
            current_revision,
        }
    }

    pub fn transport(reason: impl Into<String>, retryable: bool) -> Self {
        Self::Transport {
            reason: reason.into(),
            retryable,
        }
    }

    pub fn runtime(reason: impl Into<String>, retryable: bool) -> Self {
        Self::Runtime {
            reason: reason.into(),
            retryable,
        }
    }

    pub fn lifecycle(reason: impl Into<String>) -> Self {
        Self::Lifecycle {
            reason: reason.into(),
        }
    }

    pub fn plugin(plugin_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::PluginError {
            plugin_id: plugin_id.into(),
            reason: reason.into(),
        }
    }

    pub fn is_retryable(&self) -> bool {
        match self {
            Self::RateLimited { .. } => true,
            Self::Transport { retryable, .. } | Self::Runtime { retryable, .. } => *retryable,
            _ => false,
        }
    }

    pub fn user_message(&self) -> &str {
        match self {
            Self::Validation { reason, .. }
            | Self::NotFound { reason, .. }
            | Self::PermissionDenied { reason }
            | Self::Conflict { reason, .. }
            | Self::RateLimited { reason, .. }
            | Self::Transport { reason, .. }
            | Self::Runtime { reason, .. }
            | Self::Lifecycle { reason }
            | Self::PluginError { reason, .. } => reason,
        }
    }
}
