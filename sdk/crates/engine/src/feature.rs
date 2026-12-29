use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use prost::Message;
use uuid::Uuid;

use crate::Result;
use crate::engine::{Inner, lock};
use crate::records::{Records, Stored};
use crate::store::{self, Store};
use crate::unsaved::Unsaved;

/// A record as the server sent it.
#[derive(Clone, Debug)]
pub struct ServerRecord {
    pub id: String,
    pub workspace_id: String,
    pub version: i64,
    pub data: Vec<u8>,
}

impl ServerRecord {
    pub fn new<S: Stored>(record: &S::Record) -> Self {
        Self {
            id: S::id(record).into(),
            workspace_id: S::workspace_id(record).into(),
            version: S::version(record),
            data: record.encode_to_vec(),
        }
    }
}

pub struct Page {
    pub records: Vec<ServerRecord>,
    pub more: bool,
}

/// What the server said to a command.
pub enum Answer {
    Saved(ServerRecord),
    Deleted { version: i64 },
}

/// One feature on the device. `call` runs the app's requests against local data; the rest tells
/// the engine how this feature's messages look, so that it can do the syncing.
#[async_trait]
pub trait Feature: Send + Sync {
    /// The same name as on the server.
    fn name(&self) -> &'static str;

    /// `None` means there is no such method.
    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>>;

    /// The request for the server's `Get`.
    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8>;

    /// The request for the server's `List`, starting after a record.
    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8>;

    /// Reads the answer to either of them.
    fn read_page(&self, answer: &[u8]) -> Result<Page>;

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer>;

    /// Puts another base version into a command that hasn't been sent. `None` if it has none.
    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>>;

    /// The server refused a command for good, and it was taken back. `true` means this feature
    /// shows that itself, so it isn't listed among the problems.
    fn refused(&self, _ctx: &Context, _method: &str, _payload: &[u8], _key: &str) -> Result<bool> {
        Ok(false)
    }
}

/// Something that is only on the device, such as the text of a note while it's being written.
#[async_trait]
pub trait Service: Send + Sync {
    fn name(&self) -> &'static str;

    /// The features its answers come from. When they change, watched answers are read again.
    fn depends_on(&self) -> &'static [&'static str];

    /// Something it depends on changed. Called while others wait, so only wake up here.
    fn changed(&self) {}

    /// `None` means there is no such method.
    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>>;

    /// Started when someone signs in or the app opens, and stopped when they sign out.
    async fn run(&self, ctx: Context);
}

/// What a feature can use while it handles a request.
#[derive(Clone)]
pub struct Context {
    pub(crate) inner: Arc<Inner>,
    pub(crate) store: Arc<Store>,
    pub(crate) folder: Arc<Path>,
    /// The app's id for this command. The server gets the same one.
    pub(crate) command_id: Uuid,
}

impl Context {
    /// This feature's records on the device.
    pub fn records<S: Stored>(&self) -> Records<'_, S> {
        Records::new(self)
    }

    /// For a change the SDK makes by itself, which needs an id of its own.
    pub fn another_command(&self) -> Self {
        Self {
            command_id: Uuid::now_v7(),
            ..self.clone()
        }
    }

    pub fn unsaved(&self, service: &'static str) -> Unsaved<'_> {
        Unsaved {
            store: &self.store,
            service,
        }
    }

    /// One at a time, for what reads first and then writes. Don't use it inside itself.
    pub fn in_turn<T>(&self, work: impl FnOnce() -> T) -> T {
        let _turn = lock(&self.store.turn);
        work()
    }

    /// Watched answers of this feature or service are read again.
    pub fn changed(&self, feature: &str) {
        self.inner.changed(feature);
    }

    /// Waits until the app is in the background.
    pub async fn in_background(&self) {
        let _ = self.inner.active.subscribe().wait_for(|active| !*active).await;
    }

    pub async fn in_foreground(&self) {
        let _ = self.inner.active.subscribe().wait_for(|active| *active).await;
    }

    /// Whether a record is on this device, and not deleted.
    pub fn is_here(&self, feature: &str, id: &str) -> Result<bool> {
        self.store
            .read(|db| Ok(store::find(db, feature, id)?.is_some_and(|row| row.local.is_some())))
    }

    /// Whether this person deleted a record on this device, and can still undo it.
    pub fn was_deleted_here(&self, feature: &str, id: &str) -> Result<bool> {
        self.store.read(|db| Ok(store::deleted(db, feature, id)?.is_some()))
    }

    pub fn has_unsent(&self, feature: &str, id: &str) -> Result<bool> {
        self.store.read(|db| store::has_unsent(db, feature, id))
    }

    /// Keeps a record as the server just sent it.
    pub fn received<S: Stored>(&self, record: &S::Record) -> Result<()> {
        let record = ServerRecord::new::<S>(record);
        self.store.write(|tx| store::apply(tx, S::FEATURE, &record))?;
        self.changed(S::FEATURE);
        Ok(())
    }

    /// A folder of this account for files that belong to a workspace. They are erased with it, and
    /// when the person signs out. Its place may change, so never store the path.
    pub fn files(&self, workspace_id: &str) -> PathBuf {
        self.folder.join(workspace_id)
    }

    /// The folders of all workspaces that have files here.
    pub fn all_files(&self) -> &Path {
        &self.folder
    }

    /// An answer of the server that is also useful offline. It is asked again when `fresh`.
    pub async fn kept<Answer: Message + Default>(
        &self,
        feature: &str,
        method: &str,
        request: &impl Message,
        fresh: bool,
    ) -> Result<Option<Answer>> {
        let path = format!("{feature}/{method}");
        if fresh {
            let answer: Answer = self.ask(feature, method, request).await?;
            self.store
                .write(|tx| store::set_answer(tx, &path, &answer.encode_to_vec()))?;
            return Ok(Some(answer));
        }
        let answer = self.store.read(|db| store::answer(db, &path))?;
        Ok(answer.map(|answer| Answer::decode(answer.as_slice())).transpose()?)
    }

    /// Asks the server something that changes no records.
    pub async fn ask<Answer: Message + Default>(
        &self,
        feature: &str,
        method: &str,
        request: &impl Message,
    ) -> Result<Answer> {
        let path = format!("{feature}/{method}");
        let answer = self
            .inner
            .server
            .call(&path, Uuid::now_v7(), request.encode_to_vec())
            .await?;
        Ok(Answer::decode(answer.as_slice())?)
    }

    /// Sends bytes to a link from the server. `sent` hears how many went out.
    pub async fn send_bytes(
        &self,
        link: &str,
        md5: &str,
        bytes: Vec<u8>,
        sent: impl Fn(usize) + Send + Sync + 'static,
    ) -> Result<()> {
        self.inner.lines.send(link, md5, bytes, sent).await
    }

    /// Fetches a link from the server into a file, which is only there once it is complete.
    pub async fn fetch(&self, link: &str, to: &Path, got: impl Fn(usize) + Send) -> Result<()> {
        self.inner.lines.fetch(link, to, got).await
    }

    /// Asks the server instead. For what can't be done offline.
    pub async fn remote<Answer: Message + Default>(
        &self,
        feature: &str,
        method: &str,
        request: &impl Message,
    ) -> Result<Answer> {
        let answer = self
            .inner
            .remote(self.command_id, feature, method, request.encode_to_vec())
            .await?;
        Ok(Answer::decode(answer.as_slice())?)
    }
}
