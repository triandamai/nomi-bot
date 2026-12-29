//! Files as a screen shows them. Adding one is done as soon as it is copied. Sending it, fetching
//! previews and forgetting old copies happens in the background.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use foundation_engine::{Context, Result, SdkError, Service, now_ms};
use foundation_proto::file_transfers::*;
use foundation_proto::files::*;
use futures::{StreamExt, TryStreamExt, stream};
use prost::Message;
use tokio::sync::Notify;
use tokio::task::spawn_blocking;

use crate::place::{self, Place};
use crate::{Files, preview};

const NAME: &str = "file_transfers";
const FILES: &str = "files";
/// What is kept of files that can be fetched again.
const ROOM: i64 = 500 * 1024 * 1024;
const TELL_EVERY: Duration = Duration::from_millis(250);
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
const PREVIEWS_AT_ONCE: usize = 100;

/// What is stored for a file whose bytes are here. New fields need new numbers.
#[derive(Clone, PartialEq, Message)]
pub(crate) struct Row {
    /// As it was added. The record may be gone, when the server didn't take it.
    #[prost(message, required, tag = "1")]
    pub file: StoredFile,
    /// The server doesn't have the bytes yet, and nobody else can send them.
    #[prost(bool, tag = "2")]
    pub sending: bool,
    #[prost(string, tag = "3")]
    pub problem: String,
    #[prost(int64, tag = "4")]
    pub opened_at_ms: i64,
}

impl Row {
    pub fn read(ctx: &Context, id: &str) -> Result<Option<Self>> {
        let data = ctx.unsaved(NAME).read(id)?;
        Ok(data.map(|data| Self::decode(data.as_slice())).transpose()?)
    }

    pub fn write(&self, ctx: &Context) -> Result<()> {
        ctx.unsaved(NAME)
            .write(&self.file.id, &self.file.workspace_id, &self.encode_to_vec())?;
        ctx.changed(NAME);
        Ok(())
    }

    fn all(ctx: &Context) -> Result<Vec<Self>> {
        let ids = ctx.unsaved(NAME).ids()?;
        let rows = ids.iter().map(|id| Self::read(ctx, id));
        rows.filter_map(Result::transpose).collect()
    }
}

#[derive(Default)]
struct Moving {
    down: bool,
    done: i64,
    total: i64,
}

/// What is going on now. Nothing of it matters after a restart.
#[derive(Default)]
struct Live {
    moving: HashMap<String, Moving>,
    /// Files that someone works on, which must not be tidied away.
    busy: BTreeSet<String>,
    /// Previews that a list needs, and the workspace of each.
    wanted: BTreeMap<String, String>,
    /// Previews that couldn't be had.
    missing: BTreeSet<String>,
    opening: HashMap<String, Arc<tokio::sync::Mutex<()>>>,
}

#[derive(Default)]
pub(crate) struct Shared {
    live: Mutex<Live>,
    uploads: Notify,
    previews: Notify,
}

impl Shared {
    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn starts(&self, ctx: &Context, id: &str, down: bool, done: i64, total: i64) {
        self.live().moving.insert(id.into(), Moving { down, done, total });
        ctx.changed(NAME);
    }

    pub fn moved(&self, id: &str, bytes: usize) {
        if let Some(moving) = self.live().moving.get_mut(id) {
            moving.done += bytes as i64;
        }
    }

    /// Does the work and shows how far it is, also when nothing moves for a while.
    pub async fn showing<T>(&self, ctx: &Context, id: &str, work: impl Future<Output = T>) -> T {
        let far = || self.live().moving.get(id).map(|moving| moving.done);
        let show = async {
            let mut shown = far();
            loop {
                tokio::time::sleep(TELL_EVERY).await;
                let now = far();
                if now != shown {
                    shown = now;
                    ctx.changed(NAME);
                }
            }
        };
        tokio::select! {
            result = work => result,
            () = show => unreachable!("it never ends"),
        }
    }

    pub fn stops(&self, ctx: &Context, id: &str) {
        self.live().moving.remove(id);
        ctx.changed(NAME);
    }
}

struct Busy<'a>(&'a Shared, String);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.live().busy.remove(&self.1);
    }
}

#[derive(Default)]
pub struct FileTransfers {
    pub(crate) shared: Arc<Shared>,
}

/// The server didn't take a file. The screen shows it among the others, so it's no other problem.
/// `false` when there is no screen for it any more.
pub(crate) fn refused(ctx: &Context, request: &CreateFile, key: &str) -> Result<bool> {
    let Some(mut row) = Row::read(ctx, &request.id)? else {
        return Ok(false);
    };
    if ctx.was_deleted_here(FILES, &request.id)? {
        return Ok(true);
    }
    let (feature, owner) = (request.owner_feature.as_str(), request.owner_id.as_str());
    // Undoing a deletion sends the owner again, after this file. So it goes once more, behind it.
    if key == "deleted" && ctx.is_here(feature, owner)? && ctx.has_unsent(feature, owner)? {
        Files::make_again(ctx, row.file)?;
        return Ok(true);
    }
    row.problem = key.into();
    row.write(ctx)?;
    Ok(key != "deleted" || ctx.was_deleted_here(feature, owner)?)
}

/// Which files to drop so that the rest fits: those that weren't opened for longest.
fn too_many(mut kept: Vec<(String, i64, i64)>, room: i64) -> Vec<String> {
    kept.sort_by_key(|(_, _, opened)| -opened);
    let mut used = 0;
    let over = kept.into_iter().filter(|(_, size, _)| {
        used += size;
        used > room
    });
    over.map(|(id, _, _)| id).collect()
}

async fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    spawn_blocking(work).await.map_err(|_| SdkError::new("internal"))
}

fn as_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl FileTransfers {
    /// Until this is dropped, the file's folder isn't tidied away.
    fn busy(&self, id: &str) -> Busy<'_> {
        self.shared.live().busy.insert(id.into());
        Busy(&self.shared, id.into())
    }

    fn show(&self, ctx: &Context, file: StoredFile, row: Option<Row>) -> Result<Transfer> {
        let place = Place::of(ctx, &file)?;
        let (sending, problem) = row.map(|row| (row.sending, row.problem)).unwrap_or_default();
        let mut live = self.shared.live();
        let moving = live.moving.get(&file.id);
        let state = match moving {
            _ if !problem.is_empty() => TransferState::Failed,
            Some(moving) if moving.down => TransferState::Downloading,
            _ if file.ready => TransferState::Ready,
            Some(_) => TransferState::Uploading,
            None if sending => TransferState::Waiting,
            None => TransferState::Coming,
        };
        let percent = moving.map_or(0, |moving| (moving.done * 100 / moving.total.max(1)).clamp(0, 99));
        let preview = place.preview();
        let preview_path = if preview.exists() {
            as_text(&preview)
        } else {
            if file.has_preview && !live.missing.contains(&file.id) {
                live.wanted.insert(file.id.clone(), file.workspace_id.clone());
                self.shared.previews.notify_one();
            }
            String::new()
        };
        Ok(Transfer {
            here: place.file().exists(),
            stored: Some(file),
            state: state.into(),
            percent: percent as i32,
            problem,
            preview_path,
        })
    }

    fn show_by_id(&self, ctx: &Context, id: &str) -> Result<Transfer> {
        let row = Row::read(ctx, id)?;
        let file = ctx.records::<Files>().find(id)?;
        let file = file.or_else(|| Some(row.as_ref()?.file.clone()));
        self.show(ctx, file.ok_or_else(|| SdkError::new("not_found"))?, row)
    }

    /// The files of one record, with those the server refused.
    fn of_owner(ctx: &Context, workspace_id: &str, owner_id: &str) -> Result<Vec<(StoredFile, Option<Row>)>> {
        let mut rows: HashMap<String, Row> = Row::all(ctx)?
            .into_iter()
            .filter(|row| row.file.owner_id == owner_id)
            .map(|row| (row.file.id.clone(), row))
            .collect();
        let records = ctx.records::<Files>().list(workspace_id)?;
        let records = records.into_iter().filter(|file| file.owner_id == owner_id);
        let mut files: Vec<_> = records
            .map(|file| {
                let row = rows.remove(&file.id);
                (file, row)
            })
            .collect();
        let refused = rows.into_values().filter(|row| !row.problem.is_empty());
        files.extend(refused.map(|row| (row.file.clone(), Some(row))));
        files.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
        Ok(files)
    }

    async fn limits(ctx: &Context, fresh: bool) -> Result<Option<FileLimits>> {
        ctx.kept(FILES, "Limits", &GetFileLimits {}, fresh).await
    }

    /// Copies the file here and makes a preview.
    async fn take_in(ctx: &Context, file: &StoredFile, from: PathBuf, take: bool) -> Result<()> {
        let place = Place::of(ctx, file)?;
        in_background(move || {
            place.put(&from, take).inspect_err(|_| place.drop_all())?;
            if let Some(jpeg) = preview::of(&place.file()) {
                std::fs::write(place.preview(), jpeg)?;
            }
            Ok(())
        })
        .await?
    }

    async fn fetch(&self, ctx: &Context, file: &StoredFile, place: &Place) -> Result<()> {
        if !file.ready {
            return Err(SdkError::new("file_not_ready"));
        }
        let request = LinkFiles {
            workspace_id: file.workspace_id.clone(),
            ids: vec![file.id.clone()],
            previews: false,
        };
        let links: FileLinks = ctx.ask(FILES, "Links", &request).await?;
        let link = links.items.into_iter().next().ok_or_else(|| SdkError::new("deleted"))?;
        place.prepare()?;
        let shared = self.shared.clone();
        let id = file.id.clone();
        shared.starts(ctx, &id, true, 0, file.size);
        let got = move |bytes| shared.moved(&id, bytes);
        let path = place.file();
        let fetched = ctx.fetch(&link.url, &path, got);
        let result = self.shared.showing(ctx, &file.id, fetched).await;
        self.shared.stops(ctx, &file.id);
        result
    }

    /// Drops copies that weren't opened for longest. Never one the server doesn't have.
    fn make_room(ctx: &Context) -> Result<()> {
        let mut kept = Vec::new();
        let mut places = HashMap::new();
        for row in Row::all(ctx)? {
            let place = Place::of(ctx, &row.file)?;
            if !row.sending && place.file().exists() {
                kept.push((row.file.id.clone(), row.file.size, row.opened_at_ms));
                places.insert(row.file.id, place);
            }
        }
        for id in too_many(kept, ROOM) {
            places[&id].drop_file();
            ctx.unsaved(NAME).remove(&id)?;
        }
        Ok(())
    }

    /// Erases copies of files that are gone, as far as nobody can bring them back.
    fn tidy(&self, ctx: &Context) -> Result<()> {
        let mut stay: BTreeSet<String> = BTreeSet::new();
        for row in Row::all(ctx)? {
            let (id, feature, owner) = (&row.file.id, &row.file.owner_feature, &row.file.owner_id);
            let refused =
                !row.problem.is_empty() && (ctx.is_here(feature, owner)? || ctx.was_deleted_here(feature, owner)?);
            if refused || self.is_kept(ctx, id)? {
                stay.insert(id.clone());
            } else {
                ctx.unsaved(NAME).remove(id)?;
            }
        }
        for (id, folder) in place::all(ctx) {
            if !stay.contains(&id) && !self.is_kept(ctx, &id)? {
                place::remove(&folder);
            }
        }
        Ok(())
    }

    fn is_kept(&self, ctx: &Context, id: &str) -> Result<bool> {
        // Asked first: whoever is busy may finish between the questions.
        let busy = self.shared.live().busy.contains(id);
        Ok(busy || ctx.is_here(FILES, id)? || ctx.was_deleted_here(FILES, id)?)
    }

    async fn send_in_background(&self, ctx: &Context) {
        let mut pause = SHORTEST_PAUSE;
        let mut attempts = HashMap::new();
        loop {
            if let Err(error) = self.tidy(ctx) {
                tracing::warn!(%error, "old files couldn't be tidied away");
            }
            match self.send_waiting(ctx, &mut attempts).await {
                Ok(()) => {
                    pause = SHORTEST_PAUSE;
                    self.shared.uploads.notified().await;
                }
                Err(error) => {
                    tracing::info!(%error, "sending files again later");
                    tokio::time::sleep(SHORTEST_PAUSE).await;
                    let _ = tokio::time::timeout(pause, self.shared.uploads.notified()).await;
                    pause = LONGEST_PAUSE.min(pause * 2);
                }
            }
            ctx.in_foreground().await;
        }
    }

    async fn fetch_in_background(&self, ctx: &Context) {
        let mut pause = SHORTEST_PAUSE;
        let mut asked = false;
        loop {
            let work = async {
                if !asked {
                    Self::limits(ctx, true).await?;
                    ctx.changed(NAME);
                    asked = true;
                }
                self.fetch_previews(ctx).await
            };
            match work.await {
                Ok(()) => {
                    pause = SHORTEST_PAUSE;
                    self.shared.previews.notified().await;
                }
                Err(error) => {
                    tracing::info!(%error, "fetching previews again later");
                    tokio::time::sleep(pause).await;
                    pause = LONGEST_PAUSE.min(pause * 2);
                }
            }
            ctx.in_foreground().await;
        }
    }

    async fn fetch_previews(&self, ctx: &Context) -> Result<()> {
        loop {
            let (workspace_id, ids) = {
                let live = self.shared.live();
                let Some(workspace_id) = live.wanted.values().next().cloned() else {
                    return Ok(());
                };
                let same = live.wanted.iter().filter(|(_, workspace)| **workspace == workspace_id);
                let ids: Vec<String> = same.map(|(id, _)| id.clone()).take(PREVIEWS_AT_ONCE).collect();
                (workspace_id, ids)
            };
            let request = LinkFiles {
                workspace_id: workspace_id.clone(),
                ids: ids.clone(),
                previews: true,
            };
            let links: Result<FileLinks> = ctx.ask(FILES, "Links", &request).await;
            let links = match links {
                Ok(links) => links.items,
                Err(error) if error.is_temporary() => return Err(error),
                // Not in this workspace any more, or the server has no storage.
                Err(_) => vec![],
            };
            stream::iter(links)
                .map(|link| self.fetch_preview(ctx, &workspace_id, link))
                .buffer_unordered(4)
                .try_collect::<()>()
                .await?;
            let mut live = self.shared.live();
            for id in ids {
                if live.wanted.remove(&id).is_some() {
                    live.missing.insert(id);
                }
            }
        }
    }

    async fn fetch_preview(&self, ctx: &Context, workspace_id: &str, link: FileLink) -> Result<()> {
        let file = StoredFile {
            id: link.id.clone(),
            workspace_id: workspace_id.into(),
            ..StoredFile::default()
        };
        let _busy = self.busy(&link.id);
        let place = Place::of(ctx, &file)?;
        place.prepare()?;
        match ctx.fetch(&link.url, &place.preview(), |_| {}).await {
            Ok(()) => {
                self.shared.live().wanted.remove(&link.id);
                ctx.changed(NAME);
                Ok(())
            }
            Err(error) if error.is_temporary() => Err(error),
            Err(_) => Ok(()),
        }
    }
}

impl FileTransfersHandler for FileTransfers {
    type Context = Context;
    type Error = SdkError;

    async fn list(&self, ctx: &Context, request: ListTransfers) -> Result<TransferList> {
        let files = Self::of_owner(ctx, &request.workspace_id, &request.owner_id)?;
        let limits = Self::limits(ctx, false).await?.unwrap_or_default();
        let can_add = limits.on && files.len() < limits.most_per_owner as usize;
        let items: Result<Vec<Transfer>> = files.into_iter().map(|(file, row)| self.show(ctx, file, row)).collect();
        Ok(TransferList {
            items: items?,
            can_add,
            largest_file: limits.largest_file,
        })
    }

    async fn add(&self, ctx: &Context, request: AddFile) -> Result<Transfer> {
        let from = PathBuf::from(&request.path);
        // The server's rules, checked here first so that a mistake shows at once.
        let limits = Self::limits(ctx, false).await?.ok_or_else(SdkError::offline)?;
        if !limits.on {
            return Err(SdkError::new("files_off"));
        }
        let about = std::fs::metadata(&from)?;
        if !about.is_file() {
            return Err(SdkError::new("file_unreadable"));
        }
        if about.len() == 0 {
            return Err(SdkError::new("file_empty"));
        }
        if about.len() > limits.largest_file as u64 {
            return Err(SdkError::new("file_too_large"));
        }
        if !ctx.is_here(&request.owner_feature, &request.owner_id)? {
            return Err(SdkError::new("deleted"));
        }
        let others = Self::of_owner(ctx, &request.workspace_id, &request.owner_id)?;
        if others.len() >= limits.most_per_owner as usize {
            return Err(SdkError::new("too_many_files"));
        }
        if others.iter().any(|(file, _)| file.id == request.id) {
            return Err(SdkError::new("id_taken"));
        }
        let wanted = CreateFile {
            id: request.id,
            workspace_id: request.workspace_id,
            owner_feature: request.owner_feature,
            owner_id: request.owner_id,
            name: request.name,
            r#type: request.r#type,
            size: about.len() as i64,
        };
        let mut file = StoredFile {
            id: wanted.id.clone(),
            workspace_id: wanted.workspace_id.clone(),
            name: wanted.name.clone(),
            ..StoredFile::default()
        };
        let _busy = self.busy(&file.id);
        Self::take_in(ctx, &file, from, request.take).await?;
        // Under an id of its own: for the app this command is done now.
        file = Files::make(&ctx.another_command(), wanted)?;
        let row = Row {
            file: file.clone(),
            sending: true,
            problem: String::new(),
            opened_at_ms: now_ms(),
        };
        row.write(ctx)?;
        self.shared.uploads.notify_one();
        self.show(ctx, file, Some(row))
    }

    async fn open(&self, ctx: &Context, request: TransferRequest) -> Result<OpenedFile> {
        let id = &request.id;
        let row = Row::read(ctx, id)?;
        let record = ctx.records::<Files>().find(id)?;
        let file = record
            .or_else(|| Some(row.as_ref()?.file.clone()))
            .ok_or_else(|| SdkError::new("not_found"))?;
        let _busy = self.busy(id);
        // Asked for twice, it's still fetched once.
        let turn = self.shared.live().opening.entry(id.clone()).or_default().clone();
        let _turn = turn.lock().await;
        let place = Place::of(ctx, &file)?;
        if !place.file().exists() {
            self.fetch(ctx, &file, &place).await?;
        }
        let opened = OpenedFile {
            path: as_text(&place.file()),
            r#type: file.r#type.clone(),
        };
        let row = Row {
            opened_at_ms: now_ms(),
            // It may have been sent meanwhile.
            ..Row::read(ctx, id)?.unwrap_or(Row { file, ..Row::default() })
        };
        row.write(ctx)?;
        Self::make_room(ctx)?;
        Ok(opened)
    }

    async fn retry(&self, ctx: &Context, request: TransferRequest) -> Result<Transfer> {
        let mut row = Row::read(ctx, &request.id)?.ok_or_else(|| SdkError::new("not_found"))?;
        if !row.problem.is_empty() {
            if !ctx.is_here(FILES, &request.id)? {
                Files::make_again(ctx, row.file.clone())?;
            }
            row.problem.clear();
            row.write(ctx)?;
        }
        self.shared.uploads.notify_one();
        self.show_by_id(ctx, &request.id)
    }

    async fn remove(&self, ctx: &Context, request: TransferRequest) -> Result<Done> {
        if ctx.is_here(FILES, &request.id)? {
            let gone = DeleteFile { id: request.id.clone() };
            ctx.records::<Files>().delete(&request.id, "Delete", &gone)?;
            // The copy stays while this can be undone.
            if let Some(mut row) = Row::read(ctx, &request.id)? {
                row.problem.clear();
                row.write(ctx)?;
            }
        } else if let Some(row) = Row::read(ctx, &request.id)?
            && !row.problem.is_empty()
        {
            Place::of(ctx, &row.file)?.drop_all();
            ctx.unsaved(NAME).remove(&request.id)?;
        }
        ctx.changed(NAME);
        Ok(Done {})
    }

    async fn restore(&self, ctx: &Context, request: TransferRequest) -> Result<Transfer> {
        let again = RestoreFile { id: request.id.clone() };
        if let Some(file) = ctx.records::<Files>().restore(&request.id, "Restore", &again)? {
            return self.show(ctx, file, Row::read(ctx, &request.id)?);
        }
        let file = ctx.remote(FILES, "Restore", &again).await?;
        self.show(ctx, file, None)
    }
}

#[async_trait]
impl Service for FileTransfers {
    fn name(&self) -> &'static str {
        NAME
    }

    /// Being online again counts too.
    fn depends_on(&self) -> &'static [&'static str] {
        &[FILES, "sync"]
    }

    fn changed(&self) {
        self.shared.uploads.notify_one();
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    async fn run(&self, ctx: Context) {
        *self.shared.live() = Live::default();
        tokio::join!(self.send_in_background(&ctx), self.fetch_in_background(&ctx));
    }
}

#[cfg(test)]
mod tests {
    use super::too_many;

    #[test]
    fn the_files_not_opened_for_longest_go_first() {
        let kept = |list: &[(&str, i64, i64)]| list.iter().map(|(id, size, at)| ((*id).into(), *size, *at)).collect();
        let files = kept(&[("old", 40, 1), ("new", 40, 3), ("middle", 40, 2)]);
        assert_eq!(too_many(files, 100), ["old"]);
        assert!(too_many(kept(&[("a", 40, 1), ("b", 60, 2)]), 100).is_empty());
        assert_eq!(
            too_many(kept(&[("a", 40, 1), ("b", 60, 2), ("c", 41, 3)]), 100),
            ["b", "a"]
        );
    }
}
