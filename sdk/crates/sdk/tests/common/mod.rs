//! A device in a test: the SDK with a folder and a network of its own, against a real server.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use foundation_engine::{Engine, Listener, Options, SdkError, SecretStore};
use foundation_proto::accounts::{Session, SignInWithPasswordRequest};
use foundation_proto::agents::*;
use foundation_proto::sync::*;
use foundation_test_support::{Network, Person, Served, Setup, TestApp, app_with, new_device};
use prost::Message;
use tempfile::TempDir;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Secrets(pub Arc<Mutex<HashMap<String, String>>>);

impl SecretStore for Secrets {
    fn read(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn write(&self, key: &str, value: &str) {
        self.0.lock().unwrap().insert(key.into(), value.into());
    }
    fn delete(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

#[derive(Clone, Default)]
pub struct Events(pub Arc<Mutex<Vec<event::Kind>>>);

impl Listener for Events {
    fn on_event(&self, event: Event) {
        self.0.lock().unwrap().extend(event.kind);
    }
}

pub struct Device {
    pub engine: Option<Engine>,
    pub folder: TempDir,
    pub secrets: Secrets,
    pub events: Events,
    pub server: Served,
    pub workspace_id: String,
    pub user_id: String,
}

pub async fn live() -> TestApp {
    server(true).await
}

/// `live` passes changes on to the broker.
pub async fn server(live: bool) -> TestApp {
    server_with(Setup {
        live,
        ..Setup::default()
    })
    .await
}

#[allow(deprecated)]
pub async fn server_with(setup: Setup) -> TestApp {
    // Built together with the SDK, the server's HTTP client wants to know which TLS to use.
    let _ = rustls::crypto::ring::default_provider().install_default();
    app_with(setup).await
}

pub fn start(url: &str, folder: PathBuf, secrets: &Secrets, events: &Events) -> Engine {
    let options = Options {
        server_url: url.into(),
        data_folder: folder,
    };
    Engine::start(
        options,
        foundation_sdk::features(),
        foundation_sdk::services(),
        Box::new(secrets.clone()),
        Box::new(events.clone()),
    )
    .unwrap()
}

impl Device {
    /// A new device, signed in and up to date.
    pub async fn of(app: &TestApp, person: &Person) -> Self {
        let device = Self::signed_out(app, person).await;
        device.sign_in(person).await.unwrap();
        device.settled().await;
        device
    }

    pub async fn signed_out(app: &TestApp, person: &Person) -> Self {
        let (folder, server) = (tempfile::tempdir().unwrap(), app.serve().await);
        let (secrets, events) = (Secrets::default(), Events::default());
        let engine = start(&server.url, folder.path().into(), &secrets, &events);
        let (workspace_id, user_id) = (person.workspace_id.clone(), person.user_id.clone());
        Self {
            engine: Some(engine),
            folder,
            secrets,
            events,
            server,
            workspace_id,
            user_id,
        }
    }

    pub async fn sign_in(&self, person: &Person) -> Result<Session, SdkError> {
        let request = SignInWithPasswordRequest {
            email: person.email.clone(),
            password: person.password.clone(),
            device: new_device(),
        };
        self.call("accounts/SignInWithPassword", request).await
    }

    /// As if the app had been closed and opened again.
    pub fn restart(&mut self) {
        self.engine = None;
        self.engine = Some(start(
            &self.server.url,
            self.folder.path().into(),
            &self.secrets,
            &self.events,
        ));
    }

    pub fn close(&mut self) {
        self.engine = None;
    }

    pub async fn call<Answer: Message + Default>(&self, path: &str, request: impl Message) -> Result<Answer, SdkError> {
        let id = self.send(path, request);
        let first = self.update(&id, 0).await;
        read(first.answer, first.refusal)
    }

    /// Sends a command and doesn't wait. Gives its id.
    pub fn send(&self, path: &str, request: impl Message) -> String {
        let (feature, method) = path.split_once('/').unwrap();
        let id = Uuid::now_v7().to_string();
        let engine = self.engine.as_ref().unwrap();
        engine.send(id.clone(), feature, method, request.encode_to_vec());
        id
    }

    pub fn updates(&self, id: &str) -> Vec<CommandUpdate> {
        let events = self.events.0.lock().unwrap();
        let of_command = events.iter().filter_map(|event| match event {
            event::Kind::Command(update) if update.id == id => Some(update.clone()),
            _ => None,
        });
        of_command.collect()
    }

    /// What was reported about a command, counted from 0.
    pub async fn update(&self, id: &str, number: usize) -> CommandUpdate {
        for _ in 0..7_500 {
            if let Some(update) = self.updates(id).get(number) {
                return update.clone();
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("waited 15 seconds for report {number} of a command");
    }

    /// Starts watching, and gives the watch's id.
    pub fn watch(&self, path: &str, request: impl Message) -> String {
        let (feature, method) = path.split_once('/').unwrap();
        let id = Uuid::now_v7().to_string();
        let engine = self.engine.as_ref().unwrap();
        engine.watch(id.clone(), feature, method, request.encode_to_vec());
        id
    }

    /// Everything a watch has reported.
    pub fn reports<Answer: Message + Default>(&self, id: &str) -> Vec<Result<Answer, SdkError>> {
        let events = self.events.0.lock().unwrap();
        let of_watch = events.iter().filter_map(|event| match event {
            event::Kind::Watch(update) if update.id == id => Some(read(update.answer.clone(), update.refusal.clone())),
            _ => None,
        });
        of_watch.collect()
    }

    /// Waits until the last thing a watch reported is right.
    pub async fn sees<Answer: Message + Default>(&self, id: &str, what: &str, right: impl Fn(&Answer) -> bool) {
        until(
            what,
            async || matches!(self.reports::<Answer>(id).last(), Some(Ok(answer)) if right(answer)),
        )
        .await;
    }

    pub async fn offline(&self) {
        self.server.network(Network::Down);
    }

    pub async fn online(&self) {
        self.server.network(Network::Up);
        self.engine.as_ref().unwrap().set_active(false);
        self.engine.as_ref().unwrap().set_active(true);
    }

    pub async fn status(&self) -> SyncStatus {
        self.call("sync/Status", StatusRequest {}).await.unwrap()
    }

    pub async fn problems(&self) -> Vec<Problem> {
        self.call::<ProblemList>("sync/Problems", ProblemsRequest {})
            .await
            .unwrap()
            .items
    }

    /// Online, with nothing left to send.
    pub async fn settled(&self) {
        until("it is online and everything is sent", async || {
            let status = self.status().await;
            status.online && status.unsent == 0
        })
        .await;
    }

    pub async fn create(&self, title: &str) -> Agent {
        self.create_in(&self.workspace_id, title).await
    }

    pub async fn create_project(&self, name: &str) -> foundation_proto::projects::Project {
        self.create_project_in(&self.workspace_id, name).await
    }

    pub async fn create_project_in(&self, workspace_id: &str, name: &str) -> foundation_proto::projects::Project {
        let request = foundation_proto::projects::CreateProject {
            id: Uuid::now_v7().to_string(),
            name: name.into(),
            workspace_id: workspace_id.into(),
            ..Default::default()
        };
        self.call("projects/Create", request).await.unwrap()
    }

    pub async fn delete_project(
        &self,
        project: &foundation_proto::projects::Project,
    ) -> Result<foundation_proto::projects::DeletedProject, SdkError> {
        self.call(
            "projects/Delete",
            foundation_proto::projects::DeleteProject { id: project.id.clone() },
        )
        .await
    }

    pub async fn project(&self, name: &str) -> foundation_proto::projects::Project {
        let list: foundation_proto::projects::ProjectList = self
            .call(
                "projects/List",
                foundation_proto::projects::ListProjects {
                    workspace_id: self.workspace_id.clone(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        list.items.into_iter().find(|p| p.name == name).expect("the project")
    }

    pub async fn shows_projects(&self, names: &[&str]) {
        until(&format!("it shows projects {names:?}"), async || {
            let list: foundation_proto::projects::ProjectList = self
                .call(
                    "projects/List",
                    foundation_proto::projects::ListProjects {
                        workspace_id: self.workspace_id.clone(),
                        ..Default::default()
                    },
                )
                .await
                .unwrap();
            let got: Vec<String> = list.items.into_iter().rev().map(|p| p.name).collect();
            got == names
        })
        .await;
    }

    pub async fn create_in(&self, workspace_id: &str, name: &str) -> Agent {
        let request = CreateAgent {
            id: Uuid::now_v7().to_string(),
            name: name.into(),
            workspace_id: workspace_id.into(),
            ..CreateAgent::default()
        };
        self.call("agents/Create", request).await.unwrap()
    }

    pub async fn retitle(&self, agent: &Agent, name: &str) -> Result<Agent, SdkError> {
        let request = UpdateAgent {
            id: agent.id.clone(),
            base_version: agent.version,
            name: Some(name.into()),
            ..UpdateAgent::default()
        };
        self.call("agents/Update", request).await
    }

    pub async fn delete(&self, agent: &Agent) -> Result<DeletedAgent, SdkError> {
        self.call("agents/Delete", DeleteAgent { id: agent.id.clone() }).await
    }

    pub async fn agents(&self) -> Vec<Agent> {
        let request = ListAgents {
            workspace_id: self.workspace_id.clone(),
            ..ListAgents::default()
        };
        self.call::<AgentList>("agents/List", request).await.unwrap().items
    }

    /// Oldest first.
    pub async fn titles(&self) -> Vec<String> {
        self.agents().await.into_iter().rev().map(|a| a.name).collect()
    }

    pub async fn shows(&self, titles: &[&str]) {
        until(&format!("it shows {titles:?}"), async || self.titles().await == titles).await;
    }

    pub async fn agent(&self, name: &str) -> Agent {
        self.agents()
            .await
            .into_iter()
            .find(|a| a.name == name)
            .expect("the agent")
    }
}

fn read<Answer: Message + Default>(answer: Vec<u8>, refusal: Option<Refusal>) -> Result<Answer, SdkError> {
    match refusal {
        Some(Refusal { key, details }) => Err(SdkError { key, details }),
        None => Ok(Answer::decode(answer.as_slice()).unwrap()),
    }
}

pub async fn until(what: &str, done: impl AsyncFn() -> bool) {
    for _ in 0..300 {
        if done().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("waited 15 seconds until {what}");
}

pub async fn on_server(app: &TestApp) -> Vec<(String, i64, bool)> {
    app.agents().await
}

impl Device {
    /// Makes the stored session look an hour old, with a token the server no longer takes.
    pub fn expire_access_token(&self) {
        let mut secrets = self.secrets.0.lock().unwrap();
        let text = secrets.get_mut("session").unwrap();
        let bytes: Vec<u8> = (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect();
        let mut session = Session::decode(bytes.as_slice()).unwrap();
        session.access_token = "expired".into();
        // The device's clock is behind, so it doesn't notice by itself.
        session.access_expires_at_ms += 3_600_000;
        *text = session
            .encode_to_vec()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
    }
}
