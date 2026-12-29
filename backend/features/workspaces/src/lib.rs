//! Workspaces, their members, and invitations.
//!
//! `service.rs` holds the rules, `repo.rs` the SQL.

mod email;
mod repo;
mod service;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_proto::workspaces::WorkspacesHandler;

pub use service::Workspaces;

pub const METHODS: &[&str] = Workspaces::METHODS;

#[async_trait]
impl Feature for Workspaces {
    fn name(&self) -> &'static str {
        "workspaces"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }
}
