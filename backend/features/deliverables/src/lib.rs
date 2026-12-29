mod repo;
mod service;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_proto::deliverables::DeliverablesHandler;

pub use service::Deliverables;

#[async_trait]
impl Feature for Deliverables {
    fn name(&self) -> &'static str {
        service::FEATURE
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }

    async fn clean_up(&self) -> Result<(), AppError> {
        self.erase_deleted().await
    }
}
