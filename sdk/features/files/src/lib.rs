//! Files attached to the records of other features. `Files` keeps what is known about them in step
//! with the server, like any other feature. `FileTransfers` moves the bytes and answers screens.

mod names;
mod place;
mod preview;
mod transfers;
mod upload;

use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, now_ms};
use foundation_proto::files::*;
use prost::Message;

pub use transfers::FileTransfers;

pub struct Files;

impl Stored for Files {
    type Record = StoredFile;

    const FEATURE: &'static str = "files";

    fn id(file: &StoredFile) -> &str {
        &file.id
    }

    fn workspace_id(file: &StoredFile) -> &str {
        &file.workspace_id
    }

    fn version(file: &StoredFile) -> i64 {
        file.version
    }

    fn set_version(file: &mut StoredFile, version: i64) {
        file.version = version;
    }
}

impl Files {
    fn make(ctx: &Context, request: CreateFile) -> Result<StoredFile> {
        let file = StoredFile {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            version: 0,
            updated_at_ms: now_ms(),
            owner_feature: request.owner_feature.clone(),
            owner_id: request.owner_id.clone(),
            name: request.name.clone(),
            r#type: request.r#type.clone(),
            size: request.size,
            ready: false,
            has_preview: false,
        };
        ctx.records::<Self>().create(file, "Create", &request)
    }

    /// The same request again, for a file the server didn't take.
    fn make_again(ctx: &Context, file: StoredFile) -> Result<StoredFile> {
        let request = CreateFile {
            id: file.id,
            workspace_id: file.workspace_id,
            owner_feature: file.owner_feature,
            owner_id: file.owner_id,
            name: file.name,
            r#type: file.r#type,
            size: file.size,
        };
        Self::make(&ctx.another_command(), request)
    }
}

impl FilesHandler for Files {
    type Context = Context;
    type Error = SdkError;

    /// Only what is known about it. `file_transfers/Add` takes the bytes too.
    async fn create(&self, ctx: &Context, request: CreateFile) -> Result<StoredFile> {
        Self::make(ctx, request)
    }

    async fn upload(&self, ctx: &Context, request: UploadFile) -> Result<UploadLinks> {
        ctx.ask(Self::FEATURE, "Upload", &request).await
    }

    async fn finish(&self, ctx: &Context, request: FinishFile) -> Result<StoredFile> {
        let file = ctx.ask(Self::FEATURE, "Finish", &request).await?;
        ctx.received::<Self>(&file)?;
        Ok(file)
    }

    async fn delete(&self, ctx: &Context, request: DeleteFile) -> Result<DeletedFile> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(DeletedFile {
            id: request.id,
            version,
        })
    }

    /// What another device deleted isn't here any more, so that needs a connection.
    async fn restore(&self, ctx: &Context, request: RestoreFile) -> Result<StoredFile> {
        if let Some(file) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(file);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn get(&self, ctx: &Context, request: GetFiles) -> Result<FileList> {
        let found: Result<Vec<_>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|file| file.workspace_id == request.workspace_id);
        Ok(FileList {
            items: items.collect(),
            more: false,
        })
    }

    /// Newest first, all in one page.
    async fn list(&self, ctx: &Context, request: ListFiles) -> Result<FileList> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
        items.retain(|file| request.owner_id.as_ref().is_none_or(|owner| *owner == file.owner_id));
        items.reverse();
        Ok(FileList { items, more: false })
    }

    async fn links(&self, ctx: &Context, request: LinkFiles) -> Result<FileLinks> {
        ctx.ask(Self::FEATURE, "Links", &request).await
    }

    async fn limits(&self, ctx: &Context, request: GetFileLimits) -> Result<FileLimits> {
        let limits = ctx.kept(Self::FEATURE, "Limits", &request, true).await?;
        limits.ok_or_else(SdkError::offline)
    }
}

#[async_trait]
impl Feature for Files {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        GetFiles {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        ListFiles {
            workspace_id: workspace_id.into(),
            after_id,
            owner_id: None,
        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = FileList::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: DeletedFile::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&StoredFile::decode(answer)?)),
        })
    }

    fn rebase(&self, _: &str, _: &[u8], _: i64) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn refused(&self, ctx: &Context, method: &str, payload: &[u8], key: &str) -> Result<bool> {
        match method {
            "Create" => transfers::refused(ctx, &CreateFile::decode(payload)?, key),
            _ => Ok(false),
        }
    }
}
