use std::collections::HashMap;
use std::fmt;

use foundation_proto::common::ErrorBody;

pub type Result<T> = std::result::Result<T, SdkError>;

/// The same keys the server uses, plus `offline` and `storage`. The app turns a key into words.
#[derive(Clone, Debug, PartialEq)]
pub struct SdkError {
    pub key: String,
    pub details: HashMap<String, String>,
}

impl SdkError {
    pub fn new(key: &str) -> Self {
        Self {
            key: key.into(),
            details: HashMap::new(),
        }
    }

    pub fn invalid(key: &str, field: &str) -> Self {
        Self {
            key: key.into(),
            details: HashMap::from([("field".into(), field.into())]),
        }
    }

    /// The server couldn't be reached.
    pub fn offline() -> Self {
        Self::new("offline")
    }

    /// The same command may work later.
    pub fn is_temporary(&self) -> bool {
        matches!(self.key.as_str(), "offline" | "try_again" | "limited" | "internal")
    }
}

impl fmt::Display for SdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key)
    }
}

impl std::error::Error for SdkError {}

impl From<ErrorBody> for SdkError {
    fn from(body: ErrorBody) -> Self {
        Self {
            key: body.key,
            details: body.details,
        }
    }
}

impl From<prost::DecodeError> for SdkError {
    fn from(_: prost::DecodeError) -> Self {
        Self::new("invalid_request")
    }
}

/// Something is wrong with a file on this device, or there is no room for it.
impl From<std::io::Error> for SdkError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind::{QuotaExceeded, StorageFull};
        tracing::error!(%error, "a file on this device can't be used");
        Self::new(match error.kind() {
            StorageFull | QuotaExceeded => "device_full",
            _ => "file_unreadable",
        })
    }
}

impl From<rusqlite::Error> for SdkError {
    fn from(error: rusqlite::Error) -> Self {
        tracing::error!(%error, "the local database failed");
        Self::new("storage")
    }
}
