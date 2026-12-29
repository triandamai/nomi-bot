use std::sync::{Arc, PoisonError, RwLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, config, once, parse_id};
use foundation_proto::files::*;
use foundation_storage::{Arrived, Part, Storage};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::names::{clean_name, clean_type, how_to_open};
use crate::repo::{self, FileRow, NewFile};

pub const FEATURE: &str = "files";
/// Storage wants at least 5 MB for every part but the last.
pub const PART_SIZE: i64 = 8 * 1024 * 1024;

const MOST_PER_OWNER: i64 = 20;
const LARGEST_PREVIEW: usize = 200_000;
const PAGE: usize = 200;

pub struct Files {
    db: PgPool,
    storage: Arc<RwLock<Option<config::Storage>>>,
    owners: &'static [&'static str],
}

fn stored(row: FileRow) -> StoredFile {
    StoredFile {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        version: row.version,
        updated_at_ms: row.updated_at_ms,
        owner_feature: row.owner_feature,
        owner_id: row.owner_id.to_string(),
        name: row.name,
        r#type: row.kind,
        size: row.size,
        ready: row.ready,
        has_preview: row.has_preview,
    }
}

fn key(row: &FileRow) -> String {
    format!("{}/{}/file", row.workspace_id, row.id)
}

fn preview_key(row: &FileRow) -> String {
    format!("{}/{}/preview", row.workspace_id, row.id)
}

/// The size of every part, in order.
fn part_sizes(size: i64) -> impl Iterator<Item = i64> {
    (0..size)
        .step_by(PART_SIZE as usize)
        .map(move |start| PART_SIZE.min(size - start))
}

fn has_arrived(arrived: &[Arrived], number: u16, size: i64) -> bool {
    arrived.iter().any(|part| part.number == number && part.size == size)
}

fn check_preview(preview: Option<&[u8]>) -> Result<(), AppError> {
    match preview {
        Some(bytes) if bytes.len() > LARGEST_PREVIEW || !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) => {
            Err(AppError::invalid("invalid_preview", "preview"))
        }
        _ => Ok(()),
    }
}

async fn record(tx: &mut PgConnection, row: &FileRow) -> Result<(), AppError> {
    let change = Change {
        workspace_id: row.workspace_id,
        feature: FEATURE,
        entity_id: row.id,
        version: row.version,
        deleted: row.deleted,
    };
    changes::record(tx, change).await
}

/// A file this person may change. To anyone else it doesn't exist.
async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<FileRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Files {
    /// `owners` are the features whose records can have files.
    pub fn new(db: PgPool, _storage: Storage, settings: &config::Storage, owners: &'static [&'static str]) -> Self {
        Self::with_shared_storage(db, Arc::new(RwLock::new(Some(settings.clone()))), owners)
    }

    pub fn without_storage(db: PgPool, owners: &'static [&'static str]) -> Self {
        Self::with_shared_storage(db, Arc::new(RwLock::new(None)), owners)
    }

    /// Shares a live storage configuration handle (e.g. with `Admin`) so updates take effect without restart.
    pub fn with_shared_storage(
        db: PgPool,
        storage: Arc<RwLock<Option<config::Storage>>>,
        owners: &'static [&'static str],
    ) -> Self {
        Self { db, storage, owners }
    }

    fn current_settings(&self) -> Option<config::Storage> {
        self.storage.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn storage(&self) -> Result<(Storage, config::Storage), AppError> {
        let settings = self.current_settings().ok_or(AppError::Conflict("files_off"))?;
        let client = Storage::new(&settings).map_err(AppError::Internal)?;
        Ok((client, settings))
    }

    /// A file this person is sending. Others can't put bytes into it.
    async fn being_sent(&self, me: Uuid, id: &str) -> Result<FileRow, AppError> {
        let row = repo::find(&self.db, parse_id(id)?).await?;
        require_workspace_permission(&self.db, me, row.workspace_id, WorkspacePermission::WriteData).await?;
        if row.deleted {
            return Err(AppError::Conflict("deleted"));
        }
        if row.added_by != Some(me) {
            return Err(AppError::Forbidden);
        }
        Ok(row)
    }

    /// The running upload and the parts it has. Starts one if there is none, or if storage forgot it.
    async fn running_upload(&self, storage: &Storage, row: &FileRow) -> Result<(String, Vec<Arrived>), AppError> {
        let key = key(row);
        if let Some(upload) = &row.upload
            && let Some(arrived) = storage.parts(&key, upload).await?
        {
            return Ok((upload.clone(), arrived));
        }
        let upload = storage.start(&key, &row.kind).await?;
        if repo::set_upload(&self.db, row.id, row.upload.as_deref(), &upload).await? {
            return Ok((upload, vec![]));
        }
        // Another request was faster. The device asks again and gets that one.
        storage.cancel(&key, &upload).await?;
        Err(AppError::TryAgain)
    }

    /// Makes one file of what has arrived, and checks that it is all there.
    async fn put_together(&self, storage: &Storage, row: &FileRow) -> Result<(), AppError> {
        let key = key(row);
        // Without an upload there may still be a file, when an earlier try got this far.
        if let Some(upload) = &row.upload
            && let Some(arrived) = storage.parts(&key, upload).await?
        {
            let complete = part_sizes(row.size)
                .zip(1u16..)
                .all(|(size, number)| has_arrived(&arrived, number, size));
            if !complete {
                return Err(AppError::Conflict("file_incomplete"));
            }
            storage.finish(&key, upload, &arrived).await?;
        }
        match storage.size(&key).await? {
            Some(size) if size == row.size => Ok(()),
            _ => Err(AppError::Conflict("file_incomplete")),
        }
    }

    async fn delete_all(&self, rows: Vec<FileRow>, tx: &mut PgConnection) -> Result<bool, AppError> {
        for row in &rows {
            record(tx, row).await?;
        }
        Ok(!rows.is_empty())
    }

    /// A hundred at a time, so that nobody waits long for the lock on their workspace.
    pub(crate) async fn remove_old(&self) -> Result<(), AppError> {
        for owner in self.owners {
            loop {
                let mut tx = self.db.begin().await?;
                let rows = repo::delete_with_owner(&mut *tx, owner).await?;
                let more = self.delete_all(rows, &mut tx).await?;
                tx.commit().await?;
                if !more {
                    break;
                }
            }
        }
        loop {
            let mut tx = self.db.begin().await?;
            let rows = repo::delete_never_arrived(&mut *tx).await?;
            let more = self.delete_all(rows, &mut tx).await?;
            tx.commit().await?;
            if !more {
                break;
            }
        }
        let Ok((storage, _)) = self.storage() else {
            return Ok(());
        };
        loop {
            let rows = repo::to_erase(&self.db).await?;
            if rows.is_empty() {
                return Ok(());
            }
            for row in rows {
                // The bytes first. If this stops halfway, the next hour goes on.
                if let Some(upload) = &row.upload {
                    storage.cancel(&key(&row), upload).await?;
                }
                storage.delete(&key(&row)).await?;
                storage.delete(&preview_key(&row)).await?;
                repo::set_erased(&self.db, row.id).await?;
            }
        }
    }
}

impl FilesHandler for Files {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateFile) -> Result<StoredFile, AppError> {
        let me = ctx.user()?.user_id;
        let (_, settings) = self.storage()?;
        let id: Uuid = request.id.parse().map_err(|_| AppError::invalid("invalid_id", "id"))?;
        let (workspace_id, owner_id) = (parse_id(&request.workspace_id)?, parse_id(&request.owner_id)?);
        let owner = self.owners.iter().find(|owner| **owner == request.owner_feature);
        let owner_feature = *owner.ok_or(AppError::invalid("invalid_owner", "owner_feature"))?;
        if request.size < 1 {
            return Err(AppError::invalid("file_empty", "size"));
        }
        if request.size > settings.largest_file {
            return Err(AppError::invalid("file_too_large", "size"));
        }
        let (name, kind) = (clean_name(&request.name), clean_type(&request.r#type));
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let (bytes, files) = repo::in_use(tx, workspace_id, owner_id).await?;
            match repo::find(&mut *tx, id).await {
                Err(AppError::NotFound) => {}
                // A very late repeat, unless the id belongs to something else.
                Ok(row) if row.workspace_id == workspace_id && row.deleted => {
                    return Err(AppError::Conflict("deleted"));
                }
                Ok(row) if row.workspace_id == workspace_id && row.added_by == Some(me) => return Ok(stored(row)),
                Ok(_) => return Err(AppError::Conflict("id_taken")),
                Err(error) => return Err(error),
            }
            if !repo::owner_is_there(&mut *tx, owner_feature, workspace_id, owner_id).await? {
                return Err(AppError::Conflict("deleted"));
            }
            if files >= MOST_PER_OWNER {
                return Err(AppError::Conflict("too_many_files"));
            }
            if bytes + request.size > settings.largest_workspace {
                return Err(AppError::Conflict("workspace_full"));
            }
            let file = NewFile {
                id,
                workspace_id,
                added_by: me,
                owner_feature,
                owner_id,
                name: &name,
                kind: &kind,
                size: request.size,
            };
            let row = repo::insert(&mut *tx, file)
                .await?
                .ok_or(AppError::Conflict("id_taken"))?;
            record(tx, &row).await?;
            Ok(stored(row))
        })
        .await
    }

    async fn upload(&self, ctx: &RequestContext, request: UploadFile) -> Result<UploadLinks, AppError> {
        let me = ctx.user()?.user_id;
        let (storage, _) = self.storage()?;
        let row = self.being_sent(me, &request.id).await?;
        if row.ready {
            return Ok(UploadLinks::default());
        }
        let sizes: Vec<i64> = part_sizes(row.size).collect();
        if request.parts.len() != sizes.len() || request.parts.iter().any(|md5| md5.len() != 16) {
            return Err(AppError::invalid("invalid_parts", "parts"));
        }
        // Put together already, and only the last step is missing.
        if row.upload.is_some() && storage.size(&key(&row)).await? == Some(row.size) {
            return Ok(UploadLinks::default());
        }
        let (upload, arrived) = self.running_upload(&storage, &row).await?;
        let parts = (1u16..).zip(sizes).zip(&request.parts);
        let missing = parts.filter(|((number, size), _)| !has_arrived(&arrived, *number, *size));
        let links = missing.map(|((number, size), md5)| {
            let part = Part {
                number,
                size,
                md5: STANDARD.encode(md5),
            };
            PartLink {
                number: number.into(),
                url: storage.part_link(&key(&row), &upload, &part).into(),
            }
        });
        Ok(UploadLinks { parts: links.collect() })
    }

    async fn finish(&self, ctx: &RequestContext, request: FinishFile) -> Result<StoredFile, AppError> {
        let me = ctx.user()?.user_id;
        let (storage, _) = self.storage()?;
        check_preview(request.preview.as_deref())?;
        let row = self.being_sent(me, &request.id).await?;
        let has_preview = request.preview.is_some();
        if !row.ready {
            self.put_together(&storage, &row).await?;
            if let Some(preview) = request.preview {
                storage.put(&preview_key(&row), "image/jpeg", preview).await?;
            }
        }
        once(&self.db, ctx, async |tx| {
            let row = find_mine(tx, me, &request.id).await?;
            if row.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if row.ready {
                return Ok(stored(row));
            }
            let row = repo::set_ready(&mut *tx, row.id, has_preview).await?;
            record(tx, &row).await?;
            Ok(stored(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteFile) -> Result<DeletedFile, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedFile {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreFile) -> Result<StoredFile, AppError> {
        let me = ctx.user()?.user_id;
        let largest_workspace = self.current_settings().map_or(0, |s| s.largest_workspace);
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if row.erased {
                return Err(AppError::Conflict("deleted"));
            }
            if row.deleted {
                let (bytes, files) = repo::in_use(tx, row.workspace_id, row.owner_id).await?;
                if files >= MOST_PER_OWNER {
                    return Err(AppError::Conflict("too_many_files"));
                }
                if bytes + row.size > largest_workspace {
                    return Err(AppError::Conflict("workspace_full"));
                }
                row = repo::set_deleted(&mut *tx, row.id, false).await?;
                record(tx, &row).await?;
            }
            Ok(stored(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetFiles) -> Result<FileList, AppError> {
        let rows = self.read(ctx, &request.workspace_id, &request.ids).await?;
        Ok(FileList {
            items: rows.into_iter().map(stored).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListFiles) -> Result<FileList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let owner = request.owner_id.as_deref().map(parse_id).transpose()?;
        // One more than a page, to know whether another follows.
        let mut rows = repo::list(&self.db, workspace_id, owner, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(FileList {
            items: rows.into_iter().map(stored).collect(),
            more,
        })
    }

    async fn links(&self, ctx: &RequestContext, request: LinkFiles) -> Result<FileLinks, AppError> {
        let (storage, _) = self.storage()?;
        let rows = self.read(ctx, &request.workspace_id, &request.ids).await?;
        let there = rows
            .iter()
            .filter(|row| row.ready && (row.has_preview || !request.previews));
        let links = there.map(|row| {
            let url = if request.previews {
                storage.open_link(&preview_key(row), "image/jpeg", "inline")
            } else {
                let (kind, how) = how_to_open(&row.name, &row.kind);
                storage.open_link(&key(row), kind, &how)
            };
            FileLink {
                id: row.id.to_string(),
                url: url.into(),
            }
        });
        Ok(FileLinks { items: links.collect() })
    }

    async fn limits(&self, ctx: &RequestContext, _: GetFileLimits) -> Result<FileLimits, AppError> {
        ctx.user()?;
        let settings = self.current_settings();
        Ok(FileLimits {
            on: settings.is_some(),
            largest_file: settings.map_or(0, |s| s.largest_file),
            part_size: PART_SIZE as i32,
            most_per_owner: MOST_PER_OWNER as i32,
        })
    }
}

impl Files {
    async fn read(&self, ctx: &RequestContext, workspace_id: &str, ids: &[String]) -> Result<Vec<FileRow>, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = ids.iter().filter_map(|id| id.parse().ok()).collect();
        repo::get(&self.db, workspace_id, &ids).await
    }
}
