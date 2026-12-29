//! What every feature builds on: settings, errors, the request, Postgres and Redis.

pub mod changes;
pub mod checks;
mod commands;
pub mod config;
mod error;
mod feature;
mod http_client;
mod limiter;
pub mod outbox;
mod redis;
pub mod topics;

pub use commands::once;
pub use error::AppError;
pub use feature::{Authenticate, Command, Feature, RequestContext, SignedIn, parse_id};
pub use http_client::http_client;
pub use limiter::Limiter;
pub use redis::Redis;
