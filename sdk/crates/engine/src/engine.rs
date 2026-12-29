use std::collections::{BTreeSet, HashMap};
use std::future::poll_fn;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::Poll;

use foundation_proto::accounts::Session;
use foundation_proto::sync::{self as proto, *};
use prost::Message;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::account::{self, ME};
use crate::bytes::Lines;
use crate::feature::{Context, Feature, Service};
use crate::server::Server;
use crate::store::{self, Store};
use crate::watching::{self, Query, Wake, Watch};
use crate::{Result, SdkError, link, sync};

/// The platform's safe place for secrets, such as the Keychain.
pub trait SecretStore: Send + Sync {
    fn read(&self, key: &str) -> Option<String>;
    fn write(&self, key: &str, value: &str);
    fn delete(&self, key: &str);
}

/// Hears about changes, on the SDK's own threads. Return quickly, and don't call the SDK from here.
pub trait Listener: Send + Sync {
    fn on_event(&self, event: Event);
}

pub struct Options {
    /// Such as `https://api.example.com`.
    pub server_url: String,
    /// A folder only this app can read.
    pub data_folder: PathBuf,
}

/// What still has to be asked of the server.
#[derive(Default)]
pub(crate) struct Needs {
    pub workspaces: bool,
    pub every_workspace: bool,
    pub some: BTreeSet<String>,
}

struct Account {
    user_id: String,
    store: Arc<Store>,
    /// For its files.
    folder: Arc<Path>,
    tasks: Vec<JoinHandle<()>>,
}

pub(crate) struct Inner {
    pub server: Server,
    pub lines: Lines,
    pub features: HashMap<&'static str, Box<dyn Feature>>,
    pub needs: Mutex<Needs>,
    pub wake: Notify,
    pub active: watch::Sender<bool>,
    pub online: AtomicBool,
    #[cfg(feature = "devtools")]
    pub devtools: Arc<crate::devtools::DevTools>,
    services: HashMap<&'static str, Arc<dyn Service>>,
    watches: Mutex<HashMap<String, Watch>>,
    /// Commands that are running now, with what the sync already has to say about them. That is
    /// told after the first report.
    running: Mutex<HashMap<String, Option<CommandUpdate>>>,
    account: Mutex<Option<Account>>,
    listener: Box<dyn Listener>,
    folder: PathBuf,
    last_status: Mutex<Option<SyncStatus>>,
}

struct Sent {
    id: String,
    feature: String,
    method: String,
    payload: Vec<u8>,
}

/// The SDK. Dropping it stops all background work.
pub struct Engine {
    inner: Arc<Inner>,
    runtime: Handle,
    line: UnboundedSender<Sent>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

const SIGN_IN: &[&str] = &[
    "SignUp",
    "SignInWithCode",
    "SignInWithPassword",
    "SignInWithGoogle",
    "ResetPassword",
];

impl Engine {
    /// Call it inside a Tokio runtime. If someone was signed in, they still are.
    pub fn start(
        options: Options,
        features: Vec<Box<dyn Feature>>,
        services: Vec<Arc<dyn Service>>,
        secrets: Box<dyn SecretStore>,
        listener: Box<dyn Listener>,
    ) -> Result<Self> {
        std::fs::create_dir_all(&options.data_folder).map_err(|error| {
            tracing::error!(%error, "the data folder can't be made");
            SdkError::new("storage")
        })?;
        #[cfg(feature = "devtools")]
        let devtools = Arc::new(crate::devtools::DevTools::new());
        let server = Server::new(
            &options.server_url,
            secrets,
            #[cfg(feature = "devtools")]
            devtools.clone(),
        )?;
        let inner = Arc::new(Inner {
            lines: Lines::new(
                server.host(),
                #[cfg(feature = "devtools")]
                devtools.clone(),
            )?,
            server,
            features: features.into_iter().map(|feature| (feature.name(), feature)).collect(),
            needs: Mutex::default(),
            wake: Notify::new(),
            active: watch::Sender::new(true),
            online: AtomicBool::new(false),
            #[cfg(feature = "devtools")]
            devtools,
            services: services.into_iter().map(|service| (service.name(), service)).collect(),
            watches: Mutex::default(),
            running: Mutex::default(),
            account: Mutex::default(),
            listener,
            folder: options.data_folder,
            last_status: Mutex::default(),
        });
        #[cfg(feature = "devtools")]
        {
            let weak = Arc::downgrade(&inner);
            inner.devtools.set_on_change(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.changed("devtools");
                }
            });
        }
        if let Some(session) = inner.server.session() {
            inner.open(&session)?;
        }
        let (line, waiting) = unbounded_channel();
        tokio::spawn(run_in_order(inner.clone(), waiting));
        Ok(Self {
            inner,
            runtime: Handle::current(),
            line,
        })
    }

    /// Runs `feature/method` with an encoded request, and returns at once. What becomes of it is
    /// reported in `CommandUpdate`s. `id` is a new UUID for every command.
    pub fn send(&self, id: String, feature: &str, method: &str, payload: Vec<u8>) {
        lock(&self.inner.running).insert(id.clone(), None);
        // It's only closed when there is no engine.
        let _ = self.line.send(Sent {
            id,
            feature: feature.into(),
            method: method.into(),
            payload,
        });
    }

    /// Reports the answer to a read in `WatchUpdate`s, now and whenever it changes. A last one may
    /// still be on its way after `unwatch`.
    pub fn watch(&self, id: String, feature: &str, method: &str, payload: Vec<u8>) {
        let wake = Arc::new(Wake {
            ask: AtomicBool::new(true),
            changed: Notify::new(),
        });
        let query = Query {
            feature: feature.into(),
            method: method.into(),
            payload,
        };
        let mut watches = lock(&self.inner.watches);
        let work = watching::run(self.inner.clone(), id.clone(), wake.clone(), query);
        let task = self.runtime.spawn(work);
        let feature = feature.into();
        watches.insert(id, Watch { feature, wake, task });
    }

    pub fn unwatch(&self, id: &str) {
        lock(&self.inner.watches).remove(id);
    }

    /// Tell it when the app goes to the background and comes back.
    pub fn set_active(&self, active: bool) {
        self.inner
            .active
            .send_if_modified(|was| std::mem::replace(was, active) != active);
        if active {
            self.inner.wake.notify_one();
            self.inner.ask_again(None);
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.inner.stop_tasks();
        lock(&self.inner.watches).clear();
    }
}

/// Commands run in the order they were sent. Those that wait for the server don't hold up the rest.
async fn run_in_order(inner: Arc<Inner>, mut waiting: UnboundedReceiver<Sent>) {
    while let Some(sent) = waiting.recv().await {
        let inner = inner.clone();
        let mut work = Box::pin(async move {
            let result = inner.run(&sent).await;
            inner.ran(&sent.id, result);
        });
        let ready = poll_fn(|cx| Poll::Ready(work.as_mut().poll(cx).is_ready())).await;
        if !ready {
            tokio::spawn(work);
        }
    }
}

impl Inner {
    async fn run(self: &Arc<Self>, sent: &Sent) -> Result<Vec<u8>> {
        let command_id = Uuid::parse_str(&sent.id).map_err(|_| SdkError::new("invalid_request"))?;
        let (feature, method) = (sent.feature.as_str(), sent.method.as_str());
        match feature {
            "accounts" if SIGN_IN.contains(&method) => {
                return self.sign_in(command_id, method, sent.payload.clone()).await;
            }
            "accounts" if method == "SignOut" => return self.sign_out(command_id, sent.payload.clone()).await,
            _ => {}
        }
        if !self.is_remote(feature) {
            return self.answer(command_id, feature, method, &sent.payload).await;
        }
        let path = format!("{feature}/{method}");
        if let Some(ctx) = self.context(command_id)
            && let Some(result) = account::run(&ctx, &path, &sent.payload)
        {
            return result;
        }
        if account::is_read(&path) {
            let query = Query {
                feature: feature.into(),
                method: method.into(),
                payload: sent.payload.clone(),
            };
            return match self.ask(&query).await {
                Err(error) if error.is_temporary() => self.known(&query).await.unwrap_or(Err(error)),
                answer => answer,
            };
        }
        self.remote(command_id, feature, method, sent.payload.clone()).await
    }

    /// Whether the answers come from the server.
    pub fn is_remote(&self, feature: &str) -> bool {
        #[cfg(feature = "devtools")]
        if feature == "devtools" {
            return false;
        }
        feature != "sync" && !self.features.contains_key(feature) && !self.services.contains_key(feature)
    }

    /// Answers on the device.
    async fn answer(
        self: &Arc<Self>,
        command_id: Uuid,
        feature: &str,
        method: &str,
        payload: &[u8],
    ) -> Result<Vec<u8>> {
        #[cfg(feature = "devtools")]
        if feature == "devtools" {
            let (store, db_path) = {
                let account = lock(&self.account);
                match account.as_ref() {
                    Some(account) => (
                        Some(account.store.clone()),
                        Some(
                            store::path_for(&self.folder, &account.user_id)
                                .to_string_lossy()
                                .into_owned(),
                        ),
                    ),
                    None => (None, None),
                }
            };
            let answer = self.devtools.dispatch(method, payload, store.as_deref(), db_path, || {
                self.tell_status();
                for name in self.features.keys() {
                    self.changed(name);
                }
                self.changed("sync");
                self.changed("devtools");
            })?;
            if matches!(method, "SaveMock" | "SetMock" | "SetMocks" | "DeleteMock") {
                // What waited because of a mock may work now.
                self.wake.notify_one();
                self.ask_again(None);
            }
            return answer.ok_or_else(|| SdkError::new("not_found"));
        }
        let answer = if feature == "sync" {
            self.dispatch(&(), method, payload).await?
        } else {
            let ctx = self.context(command_id).ok_or_else(|| SdkError::new("signed_out"))?;
            match (self.features.get(feature), self.services.get(feature)) {
                (Some(feature), _) => feature.call(&ctx, method, payload).await?,
                (_, Some(service)) => service.call(&ctx, method, payload).await?,
                _ => None,
            }
        };
        answer.ok_or_else(|| SdkError::new("not_found"))
    }

    /// What the device can say to a question. `None` if only the server knows.
    pub async fn known(self: &Arc<Self>, query: &Query) -> Option<Result<Vec<u8>>> {
        if !self.is_remote(&query.feature) {
            return Some(
                self.answer(Uuid::nil(), &query.feature, &query.method, &query.payload)
                    .await,
            );
        }
        let path = format!("{}/{}", query.feature, query.method);
        self.store()?
            .read(|db| account::known(db, &path, &query.payload))
            .transpose()
    }

    /// Asks the server a question, and keeps the answer. Gives it with what wasn't sent yet.
    pub async fn ask(self: &Arc<Self>, query: &Query) -> Result<Vec<u8>> {
        let path = format!("{}/{}", query.feature, query.method);
        let payload = &query.payload;
        let Some(store) = self.store() else {
            // Few questions make sense before signing in. The server knows which.
            return self.server.call(&path, Uuid::now_v7(), payload.clone()).await;
        };
        if let Some(answer) = store.read(|db| account::only_here(db, &path, payload))? {
            return Ok(answer);
        }
        // Not held while waiting: signing out has to be able to remove the file.
        let asked_for = Arc::downgrade(&store);
        drop(store);
        let answer = self.server.call(&path, Uuid::now_v7(), payload.clone()).await;
        let store = self
            .store()
            .filter(|store| Weak::ptr_eq(&asked_for, &Arc::downgrade(store)))
            .ok_or_else(|| SdkError::new("signed_out"))?;
        match answer {
            Ok(answer) => store.write(|tx| {
                account::keep(tx, &path, payload, &answer)?;
                Ok(account::known(tx, &path, payload)?.unwrap_or(answer))
            }),
            Err(error) => {
                if error.key == "signed_out" {
                    self.signed_out();
                } else if !error.is_temporary() {
                    store.write(|tx| account::forget(tx, &path, payload))?;
                    store.scrub()?;
                }
                Err(error)
            }
        }
    }

    pub fn tell(&self, kind: event::Kind) {
        self.listener.on_event(Event { kind: Some(kind) });
    }

    /// The first report about a command, and whatever came after it meanwhile.
    fn ran(&self, id: &str, result: Result<Vec<u8>>) {
        let mut running = lock(&self.running);
        let later = running.remove(id).flatten();
        let waiting = || {
            let store = self.store();
            store.is_some_and(|store| store.read(|db| store::is_waiting(db, id)).unwrap_or(false))
        };
        let first = match result {
            Ok(answer) => {
                let saved = later.is_some() || waiting();
                let state = if saved { CommandState::Saved } else { CommandState::Done };
                report(id, state, Ok(answer))
            }
            Err(error) => report(id, CommandState::Refused, Err(error)),
        };
        self.tell(event::Kind::Command(first));
        if let Some(later) = later {
            self.tell(event::Kind::Command(later));
        }
    }

    /// The last report about a command.
    fn finished(&self, update: CommandUpdate) {
        let mut running = lock(&self.running);
        match running.get_mut(&update.id) {
            Some(later) => *later = Some(update),
            None => self.tell(event::Kind::Command(update)),
        }
    }

    /// The server ran it.
    pub fn done(&self, id: &str, answer: Vec<u8>) {
        self.finished(report(id, CommandState::Done, Ok(answer)));
    }

    /// Nothing has to be sent any more, because of what the person did next.
    pub fn unnecessary(&self, ids: Vec<String>) {
        ids.iter().for_each(|id| self.done(id, vec![]));
    }

    pub fn refused(&self, ids: Vec<String>, error: &SdkError) {
        for id in ids {
            self.finished(report(&id, CommandState::Refused, Err(error.clone())));
        }
    }

    /// Data on the device changed. Watches that show it are read again.
    pub fn changed(&self, feature: &str) {
        for service in self.services.values() {
            if service.depends_on().contains(&feature) {
                service.changed();
            }
        }
        for watch in lock(&self.watches).values() {
            let depends = || {
                let service = self.services.get(watch.feature.as_str());
                service.is_some_and(|service| service.depends_on().contains(&feature))
            };
            #[cfg(feature = "devtools")]
            let devtools_watch = watch.feature == "devtools";
            #[cfg(not(feature = "devtools"))]
            let devtools_watch = false;
            if watch.feature == feature || watch.feature == "sync" || devtools_watch || depends() {
                watch.wake.changed.notify_one();
            }
        }
    }

    /// The server may have something new for one feature, or for all.
    pub fn ask_again(&self, feature: Option<&str>) {
        for watch in lock(&self.watches).values() {
            if feature.is_none_or(|feature| feature == watch.feature) {
                watch.wake.ask.store(true, Ordering::Release);
                watch.wake.changed.notify_one();
            }
        }
    }

    pub fn store(&self) -> Option<Arc<Store>> {
        lock(&self.account).as_ref().map(|account| account.store.clone())
    }

    /// What features work with. `None` when nobody is signed in.
    pub fn context(self: &Arc<Self>, command_id: Uuid) -> Option<Context> {
        let account = lock(&self.account);
        account.as_ref().map(|account| Context {
            inner: self.clone(),
            store: account.store.clone(),
            folder: account.folder.clone(),
            command_id,
        })
    }

    fn open(self: &Arc<Self>, session: &Session) -> Result<()> {
        let user_id = session.user.as_ref().map(|user| user.id.clone()).unwrap_or_default();
        // It becomes a file name.
        Uuid::parse_str(&user_id).map_err(|_| SdkError::new("internal"))?;
        let store = Arc::new(Store::open(&store::path_for(&self.folder, &user_id))?);
        store.write(|tx| {
            store::forget_old_deletions(tx)?;
            match &session.user {
                Some(user) if store::answer(tx, ME)?.is_none() => store::set_answer(tx, ME, &user.encode_to_vec()),
                _ => Ok(()),
            }
        })?;
        *lock(&self.needs) = Needs {
            workspaces: true,
            every_workspace: true,
            some: BTreeSet::new(),
        };
        let mut tasks = vec![
            tokio::spawn(sync::run(self.clone(), store.clone())),
            tokio::spawn(link::run(self.clone())),
        ];
        let folder: Arc<Path> = store::files_for(&self.folder, &user_id).into();
        for service in self.services.values() {
            let service = service.clone();
            let ctx = Context {
                inner: self.clone(),
                store: store.clone(),
                folder: folder.clone(),
                command_id: Uuid::nil(),
            };
            tasks.push(tokio::spawn(async move { service.run(ctx).await }));
        }
        *lock(&self.account) = Some(Account {
            user_id,
            store,
            folder,
            tasks,
        });
        self.tell_status();
        self.ask_again(None);
        Ok(())
    }

    async fn sign_in(self: &Arc<Self>, command_id: Uuid, method: &str, payload: Vec<u8>) -> Result<Vec<u8>> {
        let answer = self
            .server
            .send(&format!("accounts/{method}"), command_id, payload, None)
            .await?;
        let mut session = Session::decode(answer.as_slice())?;
        self.stop_tasks();
        self.server.set_session(Some(session.clone()));
        self.open(&session)?;
        // The app has no use for them, and can't leak what it doesn't have.
        session.access_token.clear();
        session.refresh_token.clear();
        Ok(session.encode_to_vec())
    }

    /// Works offline too. Then the server ends the session when its token runs out.
    async fn sign_out(&self, command_id: Uuid, payload: Vec<u8>) -> Result<Vec<u8>> {
        let answer = self.server.call("accounts/SignOut", command_id, payload).await;
        if let Err(error) = &answer {
            tracing::warn!(%error, "the server wasn't told about signing out");
        }
        let account = self.stop_tasks();
        self.server.set_session(None);
        if let Some(Account {
            user_id,
            tasks,
            store,
            folder,
        }) = account
        {
            // Windows doesn't delete files that are in use.
            for task in tasks {
                let _ = task.await;
            }
            drop(store);
            store::remove(&store::path_for(&self.folder, &user_id));
            store::remove_files(&folder);
        }
        self.tell_status();
        self.ask_again(None);
        Ok(vec![])
    }

    /// The server ended the session. What wasn't sent stays, for when this person signs in again.
    pub fn signed_out(&self) {
        self.server.set_session(None);
        self.stop_tasks();
        self.tell_status();
        self.ask_again(None);
    }

    fn stop_tasks(&self) -> Option<Account> {
        self.online.store(false, Ordering::Relaxed);
        let account = lock(&self.account).take()?;
        account.tasks.iter().for_each(JoinHandle::abort);
        Some(account)
    }

    /// Has the server do something right away.
    pub async fn remote(&self, command_id: Uuid, feature: &str, method: &str, payload: Vec<u8>) -> Result<Vec<u8>> {
        let path = format!("{feature}/{method}");
        let mut answer = self.server.call(&path, command_id, payload.clone()).await;
        // The answer may have been lost on the way. The same id makes asking again safe.
        if answer.as_ref().is_err_and(|error| error.key == "offline") {
            answer = self.server.call(&path, command_id, payload).await;
        }
        match &answer {
            Ok(_) if self.store().is_some() => {
                let mut needs = lock(&self.needs);
                needs.workspaces |= feature == "workspaces";
                needs.every_workspace |= self.features.contains_key(feature);
                drop(needs);
                self.wake.notify_one();
                self.ask_again(Some(feature));
            }
            Err(error) if error.key == "signed_out" && self.store().is_some() => self.signed_out(),
            _ => {}
        }
        answer
    }

    /// Something was saved on the device and queued.
    pub fn wrote(&self, feature: &str) {
        self.changed(feature);
        self.tell_status();
        self.wake.notify_one();
    }

    fn status_now(&self) -> SyncStatus {
        let store = self.store();
        let (unsent, problems) = store
            .as_ref()
            .and_then(|store| store.read(store::counts).ok())
            .unwrap_or_default();
        SyncStatus {
            signed_in: store.is_some(),
            online: self.online.load(Ordering::Relaxed),
            unsent,
            problems,
        }
    }

    /// Only when it's different from what the app heard last.
    pub fn tell_status(&self) {
        let mut last = lock(&self.last_status);
        let status = self.status_now();
        if last.as_ref() != Some(&status) {
            *last = Some(status);
            self.tell(event::Kind::Status(status));
            drop(last);
            self.changed("sync");
        }
    }
}

fn report(id: &str, state: CommandState, result: Result<Vec<u8>>) -> CommandUpdate {
    let (answer, refusal) = match result {
        Ok(answer) => (answer, None),
        Err(error) => (vec![], Some(watching::refusal(error))),
    };
    CommandUpdate {
        id: id.into(),
        state: state.into(),
        answer,
        refusal,
    }
}

impl SyncHandler for Inner {
    type Context = ();
    type Error = SdkError;

    async fn status(&self, _: &(), _: StatusRequest) -> Result<SyncStatus> {
        Ok(self.status_now())
    }

    async fn problems(&self, _: &(), _: ProblemsRequest) -> Result<ProblemList> {
        let items = self.store().map(|store| store.read(store::problems)).transpose()?;
        Ok(ProblemList {
            items: items.unwrap_or_default(),
        })
    }

    async fn dismiss(&self, _: &(), request: DismissRequest) -> Result<proto::Done> {
        if let Some(store) = self.store() {
            store.write(|tx| store::dismiss(tx, request.id))?;
            self.tell_status();
        }
        Ok(proto::Done {})
    }

    async fn here(&self, _: &(), _: HereRequest) -> Result<Place> {
        let id = self.store().map(|store| account::here(&store)).transpose()?;
        Ok(Place {
            workspace_id: id.unwrap_or_default(),
        })
    }

    async fn choose(&self, _: &(), request: ChooseRequest) -> Result<Place> {
        let store = self.store().ok_or_else(|| SdkError::new("signed_out"))?;
        account::choose(&store, &request.workspace_id)?;
        self.changed("sync");
        self.here(&(), HereRequest {}).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoSecrets;

    impl SecretStore for NoSecrets {
        fn read(&self, _: &str) -> Option<String> {
            None
        }
        fn write(&self, _: &str, _: &str) {}
        fn delete(&self, _: &str) {}
    }

    #[derive(Clone, Default)]
    struct Told(Arc<Mutex<Vec<(String, CommandState)>>>);

    impl Listener for Told {
        fn on_event(&self, event: Event) {
            if let Some(event::Kind::Command(update)) = event.kind {
                lock(&self.0).push((update.id.clone(), update.state()));
            }
        }
    }

    /// The server can be so fast that the sync has its answer before the command's own work ends.
    #[tokio::test]
    async fn saved_is_always_told_before_done() {
        let told = Told::default();
        let options = Options {
            server_url: "http://localhost:1".into(),
            data_folder: std::env::temp_dir(),
        };
        let engine = Engine::start(options, vec![], vec![], Box::new(NoSecrets), Box::new(told.clone())).unwrap();
        let inner = &engine.inner;
        lock(&inner.running).insert("a".into(), None);
        inner.done("a", vec![]);
        assert!(lock(&told.0).is_empty(), "not before the first report");
        inner.ran("a", Ok(vec![]));
        inner.done("b", vec![]);
        let expected = [
            ("a", CommandState::Saved),
            ("a", CommandState::Done),
            ("b", CommandState::Done),
        ];
        assert_eq!(*lock(&told.0), expected.map(|(id, state)| (id.to_owned(), state)));
    }
}
