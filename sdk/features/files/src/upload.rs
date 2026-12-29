//! Sends the bytes of files. Storage knows which parts it has, so after an interruption only the
//! missing ones go out.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use foundation_engine::{Context, Result, SdkError};
use foundation_proto::files::*;
use futures::{StreamExt, TryStreamExt, stream};
use md5::{Digest, Md5};
use tokio::task::spawn_blocking;

use crate::Files;
use crate::place::Place;
use crate::transfers::{FileTransfers, Row};

const PARTS_AT_ONCE: usize = 2;
const MOST_ATTEMPTS: u32 = 5;
const PART_SIZE: i32 = 8 * 1024 * 1024;

fn read_part(path: &Path, number: i32, part_size: usize) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start((number as u64 - 1) * part_size as u64))?;
    let mut bytes = Vec::new();
    file.take(part_size as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn hashes(path: &Path, size: i64, part_size: usize) -> Result<Vec<Vec<u8>>> {
    let parts = (size as usize).div_ceil(part_size) as i32;
    (1..=parts)
        .map(|number| Ok(Md5::digest(read_part(path, number, part_size)?).to_vec()))
        .collect()
}

async fn in_background<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    spawn_blocking(work).await.map_err(|_| SdkError::new("internal"))?
}

impl FileTransfers {
    /// Sends every file the server is waiting for. Fails if some have to be tried again.
    pub(crate) async fn send_waiting(&self, ctx: &Context, attempts: &mut HashMap<String, u32>) -> Result<()> {
        let mut again = Ok(());
        for id in ctx.unsaved("file_transfers").ids()? {
            let Some(row) = Row::read(ctx, &id)?.filter(|row| row.sending && row.problem.is_empty()) else {
                continue;
            };
            // Without a version, the server hasn't heard of it yet.
            let Some(file) = ctx.records::<Files>().find(&id)?.filter(|file| file.version > 0) else {
                continue;
            };
            let result = self.send_file(ctx, &file).await;
            self.shared.stops(ctx, &id);
            let problem = match result {
                Ok(()) => {
                    attempts.remove(&id);
                    continue;
                }
                Err(error) if error.is_temporary() => return Err(error),
                Err(error) => error,
            };
            let count = attempts.entry(id.clone()).or_default();
            *count += 1;
            let may_work = matches!(problem.key.as_str(), "link_refused" | "file_incomplete" | "storage");
            if may_work && *count < MOST_ATTEMPTS {
                again = Err(problem);
                continue;
            }
            attempts.remove(&id);
            let key = match problem.key.as_str() {
                "not_found" => "deleted",
                _ if may_work => "upload_failed",
                key => key,
            };
            // Removed meanwhile, so there is nothing to report.
            if ctx.is_here("files", &id)? {
                Row {
                    problem: key.into(),
                    ..row
                }
                .write(ctx)?;
            }
        }
        again
    }

    async fn send_file(&self, ctx: &Context, file: &StoredFile) -> Result<()> {
        let place = Place::of(ctx, file)?;
        if !file.ready {
            let path = place.file();
            self.send_parts(ctx, file, path).await?;
            let preview = std::fs::read(place.preview()).ok();
            let request = FinishFile {
                id: file.id.clone(),
                preview,
            };
            let done: StoredFile = ctx.ask("files", "Finish", &request).await?;
            ctx.received::<Files>(&done)?;
        }
        if let Some(mut row) = Row::read(ctx, &file.id)? {
            row.sending = false;
            row.write(ctx)?;
        }
        Ok(())
    }

    async fn send_parts(&self, ctx: &Context, file: &StoredFile, path: PathBuf) -> Result<()> {
        let limits: Option<FileLimits> = ctx.kept("files", "Limits", &GetFileLimits {}, false).await?;
        let part_size = limits.map_or(PART_SIZE, |limits| limits.part_size).max(1) as usize;
        let (from, size) = (path.clone(), file.size);
        let parts = in_background(move || hashes(&from, size, part_size)).await?;
        let request = UploadFile {
            id: file.id.clone(),
            parts: parts.clone(),
        };
        let missing: UploadLinks = ctx.ask("files", "Upload", &request).await?;
        let length = |number: i32| (size - i64::from(number - 1) * part_size as i64).min(part_size as i64);
        let left: i64 = missing.parts.iter().map(|part| length(part.number)).sum();
        self.shared.starts(ctx, &file.id, false, size - left, size);
        let (parts, path) = (&parts, &path);
        let sending = stream::iter(missing.parts)
            .map(|link| async move {
                if !ctx.is_here("files", &file.id)? {
                    return Err(SdkError::new("deleted"));
                }
                let from = path.clone();
                let bytes = in_background(move || read_part(&from, link.number, part_size)).await?;
                let md5 = parts
                    .get(link.number as usize - 1)
                    .ok_or_else(|| SdkError::new("internal"))?;
                let (shared, id) = (self.shared.clone(), file.id.clone());
                let sent = move |bytes| shared.moved(&id, bytes);
                ctx.send_bytes(&link.url, &STANDARD.encode(md5), bytes, sent).await
            })
            .buffer_unordered(PARTS_AT_ONCE)
            .try_collect();
        self.shared.showing(ctx, &file.id, sending).await
    }
}
