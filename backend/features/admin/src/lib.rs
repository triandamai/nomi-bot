//! Base admin platform feature: auth provider configuration, maintenance mode, storage
//! configuration, user management, admin staff RBAC, and workspace RBAC management.

mod handler;
mod service;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_proto::admin::AdminHandler;

pub use handler::AdminFeature;
pub use service::{Admin, MaintenanceState, StorageConfigInput, StorageConfigView};

pub const METHODS: &[&str] = AdminFeature::METHODS;

#[async_trait]
impl Feature for AdminFeature {
    fn name(&self) -> &'static str {
        "admin"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }
}
