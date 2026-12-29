//! Files attached to the records of other features. Devices send and fetch the bytes straight from
//! storage; this decides who may, and remembers what is there.

mod names;
mod repo;
mod service;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_proto::files::FilesHandler;

pub use service::{Files, PART_SIZE};

#[async_trait]
impl Feature for Files {
    fn name(&self) -> &'static str {
        service::FEATURE
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }

    async fn clean_up(&self) -> Result<(), AppError> {
        self.remove_old().await
    }
}
