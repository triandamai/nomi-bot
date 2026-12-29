//! What every feature on the device builds on: local data, unsent commands, and staying in step
//! with the server.
//!
//! The app sends commands with [`Engine::send`] and watches answers with [`Engine::watch`], using
//! the same messages as the server. Everything comes back as events. A feature answers from the
//! device; anything else goes to the server.

mod account;
mod bytes;
pub mod checks;
#[cfg(feature = "devtools")]
mod devtools;
mod engine;
mod error;
mod feature;
mod link;
mod records;
mod server;
mod store;
mod sync;
mod unsaved;
mod watching;

pub use engine::{Engine, Listener, Options, SecretStore};
pub use error::{Result, SdkError};
pub use feature::{Answer, Context, Feature, Page, ServerRecord, Service};
pub use records::{Records, Stored};
pub use unsaved::Unsaved;

/// Milliseconds since 1970, by this device's clock.
pub fn now_ms() -> i64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .map_or(0, |time| time.as_millis() as i64)
}

/// An id for something new. Later ones sort after earlier ones.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
