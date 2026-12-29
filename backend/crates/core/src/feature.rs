//! How a feature plugs into the server.

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppError;

/// Who is asking, for as long as one request runs.
#[derive(Clone, Debug)]
pub struct RequestContext {
    pub request_id: Uuid,
    pub signed_in: Option<SignedIn>,
    /// Given for anything that may be sent again. See [`once`](crate::once).
    pub command: Option<Command>,
}

/// The id a client gave to what it wants done. It keeps it when it tries again.
#[derive(Clone, Debug)]
pub struct Command {
    pub id: Uuid,
    /// Of the method and what was sent with it.
    pub hash: [u8; 32],
}

impl Command {
    pub fn new(id: Uuid, path: &str, payload: &[u8]) -> Self {
        let hash = Sha256::new()
            .chain_update(path)
            .chain_update([0])
            .chain_update(payload)
            .finalize();
        Self { id, hash: hash.into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignedIn {
    pub user_id: Uuid,
    pub device_id: Uuid,
}

impl RequestContext {
    /// The person asking, or `signed_out`. Call it first in every method that isn't public.
    pub fn user(&self) -> Result<SignedIn, AppError> {
        self.signed_in.ok_or(AppError::SignedOut)
    }
}

/// One feature, reached at `POST /api/{name}/{method}`. Usually two lines, handing over to the
/// `dispatch` function that `scripts/proto gen` writes.
#[async_trait]
pub trait Feature: Send + Sync {
    fn name(&self) -> &'static str;

    /// `None` means there is no such method.
    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError>;

    /// Runs every hour, to remove what isn't needed any more.
    async fn clean_up(&self) -> Result<(), AppError> {
        Ok(())
    }
}

/// Turns an access token into a person.
#[async_trait]
pub trait Authenticate: Send + Sync {
    /// `None` when the token isn't valid any more. An error means that couldn't be checked, which
    /// must not sign anyone out.
    async fn authenticate(&self, access_token: &str) -> Result<Option<SignedIn>, AppError>;
}

/// Reads an id a client sent. One that isn't even an id can't belong to anything.
pub fn parse_id(id: &str) -> Result<Uuid, AppError> {
    id.parse().map_err(|_| AppError::NotFound)
}
