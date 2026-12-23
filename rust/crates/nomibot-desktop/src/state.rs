use nomibot_agent::{
    cli_follows_permission_level, detect_cli_subscriptions, subscription_specs,
    CliSubscriptionStatus, DiscoveredModel,
};
use nomibot_core::*;
use nomibot_engine::{EngineConfig, EngineGatewayAdapter, NomiBotEngine};
use nomibot_host_gateway::{build_gateway_router, GatewayState};
use nomibot_plugins::InMemorySecretStore;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::broadcast;

use crate::auth::{
    current_time_ms, AuthFlowState, AuthLocale, AuthSession, AuthStep, AUTH_LOCALE_META_KEY,
    AUTH_SESSION_META_KEY,
};
use crate::ds::blocks::{
    ArtifactViewTab, ConsoleLevel, ConsoleLineView, FileChipStatus, PlanRunState,
};
use crate::ds::shapes::{resolve_agent_look, AgentShapeName, AgentTone};
use crate::ds::tokens::CrewId;
use crate::permissions::{ComputerPermissionsState, PERMISSIONS_COMPLETED_META_KEY};

pub const CHAT_PAGE_SIZE: usize = 20;
pub const SHOWCASE_PAGE_SIZE: usize = 2;
pub const AGENT_SETUP_COMPLETED_META_KEY: &str = "onboarding.agent_setup_v1";
pub const DEFAULT_CLI_FLAVOR_META_KEY: &str = "workspace.default_cli_flavor";
pub const SESSION_MODEL_SELECTION_META_KEY: &str = "workspace.session_model_selection";
pub const ANTIGRAVITY_AUTH_CODE_META_KEY: &str = "provider.antigravity.auth_code";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsGalleryTab {
    Overview,
    Chat,
    CodeDiff,
    Actions,
    Media,
}

#[derive(Debug, Clone)]
pub struct ComposerAttachment {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub path: std::path::PathBuf,
    pub size_bytes: u64,
    pub status: FileChipStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPage {
    Home,
    ShowcaseSession,
    Chats,
    Channels,
    WorkspaceHub,
    Scout,
    Workflows,
    Plugins,
    Host,
    DesignSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceHubTab {
    Account,
    Scout,
    Workflows,
    Plugins,
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioProjectKind {
    Video,
    Presentation,
    Code,
}

impl StudioProjectKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Presentation => "Presentation",
            Self::Code => "Code",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioFilter {
    All,
    Video,
    Presentation,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioProjectSession {
    pub id: String,
    pub title: String,
    pub kind: StudioProjectKind,
    pub subtitle: String,
    pub updated_label: String,
    pub agent_id: String,
    pub thread_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailTab {
    Crew,
    Studio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewFilter {
    All,
    Unread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginTab {
    Providers,
    Tools,
    Mcp,
    Skills,
    Context,
    Memory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelPickerProvider {
    Cli(AcpFlavor),
    Api(ProviderKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelFetchState {
    Idle,
    Loading,
    Loaded(Vec<DiscoveredModel>),
    Error(String),
}

impl ModelPickerProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cli(AcpFlavor::Antigravity) => "Antigravity",
            Self::Cli(AcpFlavor::Codex) => "Codex",
            Self::Cli(AcpFlavor::Grok) => "Grok Build",
            Self::Cli(AcpFlavor::ClaudeCode) => "Claude",
            Self::Cli(AcpFlavor::Muse) => "Muse",
            Self::Cli(AcpFlavor::OpenCode) => "OpenCode",
            Self::Cli(AcpFlavor::Pi) => "Pi",
            Self::Cli(AcpFlavor::GeminiCli) => "Gemini CLI",
            Self::Cli(_) => "External CLI",
            Self::Api(ProviderKind::Ollama) => "Ollama (Local)",
            Self::Api(ProviderKind::Anthropic) => "Anthropic API",
            Self::Api(ProviderKind::OpenAiCompatible) => "OpenAI API",
            Self::Api(ProviderKind::Gemini) => "Gemini API",
            Self::Api(ProviderKind::DeepSeek) => "DeepSeek API",
            Self::Api(_) => "Custom API",
        }
    }
}

pub const MODEL_PICKER_CLI_PROVIDERS: &[ModelPickerProvider] = &[
    ModelPickerProvider::Cli(AcpFlavor::Antigravity),
    ModelPickerProvider::Cli(AcpFlavor::Codex),
    ModelPickerProvider::Cli(AcpFlavor::Grok),
    ModelPickerProvider::Cli(AcpFlavor::ClaudeCode),
    ModelPickerProvider::Cli(AcpFlavor::Muse),
    ModelPickerProvider::Cli(AcpFlavor::OpenCode),
    ModelPickerProvider::Cli(AcpFlavor::Pi),
    ModelPickerProvider::Cli(AcpFlavor::GeminiCli),
];

pub const MODEL_PICKER_API_PROVIDERS: &[ModelPickerProvider] = &[
    ModelPickerProvider::Api(ProviderKind::Ollama),
    ModelPickerProvider::Api(ProviderKind::Anthropic),
    ModelPickerProvider::Api(ProviderKind::OpenAiCompatible),
    ModelPickerProvider::Api(ProviderKind::Gemini),
    ModelPickerProvider::Api(ProviderKind::DeepSeek),
];

pub struct DesktopAppState {
    pub runtime: Arc<Runtime>,
    pub engine: Arc<NomiBotEngine>,
    pub gateway_addr: String,

    pub auth: AuthFlowState,
    pub last_auth_countdown_sec: Option<u64>,
    pub permissions: ComputerPermissionsState,
    pub permissions_reopened_from_app: bool,
    pub last_permissions_poll_ms: u64,
    pub agent_setup_completed: bool,
    pub agent_setup_reopened_from_app: bool,
    pub default_cli_flavor: Option<AcpFlavor>,
    pub antigravity_auth_code_saved: bool,

    pub active_page: NavPage,
    pub workspace_hub_tab: WorkspaceHubTab,
    pub rail_open: bool,
    pub rail_tab: RailTab,
    pub crew_filter: CrewFilter,
    pub studio_filter: StudioFilter,
    pub studio_projects: Vec<StudioProjectSession>,
    pub selected_studio_project_id: Option<String>,
    pub active_plugin_tab: PluginTab,
    pub showcase_filter: String,
    pub inspector_open: bool,
    pub dark_mode: bool,

    pub command_palette_open: bool,
    pub command_query: String,
    pub model_picker_open: bool,
    pub model_picker_provider: ModelPickerProvider,
    pub model_picker_apply_all: bool,
    pub model_picker_cache: HashMap<ModelPickerProvider, ModelFetchState>,
    pub new_crew_dialog_open: bool,
    pub new_crew_runtime: AgentRuntimeKind,
    pub new_crew_acp_flavor: AcpFlavor,
    pub new_crew_shape: AgentShapeName,
    pub new_crew_tone: AgentTone,
    pub cli_subscriptions: Vec<CliSubscriptionStatus>,
    pub selected_provider_preset: ProviderKind,

    pub selected_agent_id: String,
    pub selected_channel_id: Option<String>,
    pub selected_thread_id: Option<String>,

    pub overview: Option<WorkspaceOverviewSnapshot>,
    pub conversation: Option<ConversationSnapshot>,
    pub scout: Option<ScoutDashboardSnapshot>,
    pub workflows: Option<WorkflowListSnapshot>,
    pub plugins: Option<PluginsStudioSnapshot>,
    pub memory: Option<MemoryExplorerSnapshot>,
    pub host_status: Option<HostStatusSnapshot>,

    pub streaming_draft: String,
    pub streaming_thinking: String,
    pub status_banner: Option<String>,
    pub toast_message: Option<String>,
    pub sidebar_search: String,
    pub expanded_reasoning: HashSet<String>,
    pub collapsed_files: HashSet<String>,
    pub expanded_shell_outputs: HashSet<String>,
    pub artifact_tabs: HashMap<String, ArtifactViewTab>,
    pub message_feedback: HashMap<String, bool>,
    pub composer_attachments: Vec<ComposerAttachment>,
    pub console_open: bool,
    pub console_logs: Vec<ConsoleLineView>,

    pub ds_tab: DsGalleryTab,
    pub demo_thinking_open: bool,
    pub demo_console_open: bool,
    pub demo_artifact_tab: ArtifactViewTab,
    pub demo_approval_state: ApprovalStatus,
    pub demo_selection_checked: Vec<bool>,
    pub demo_selection_confirmed: bool,
    pub demo_decision_pick: Option<usize>,
    pub demo_clarify_pick: Option<String>,
    pub demo_reminder_done: bool,
    pub demo_plan_state: PlanRunState,
    pub demo_voice_playing: bool,
    pub demo_voice_transcript_open: bool,
    pub demo_citations_open: bool,
    pub demo_memory_open: bool,
    pub demo_memory_undone: bool,
    pub showcase_extra_messages: Vec<(String, Vec<String>)>,
    pub showcase_visible_turns: usize,
    pub chat_page_limit: usize,
    pub chat_has_more: bool,

    pub last_mcp_grant_token: Option<String>,
    pub event_rx: broadcast::Receiver<DomainEventEnvelope>,
    pub live_rx: broadcast::Receiver<LiveNotification>,
}

impl DesktopAppState {
    pub fn boot() -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("nomibot-engine")
                .build()
                .expect("failed to build Tokio runtime"),
        );

        let cfg = EngineConfig::default_desktop();
        let secrets = InMemorySecretStore::new();
        let engine = NomiBotEngine::open(cfg.clone(), secrets).expect("failed to open NomiBot engine");

        let gw_engine = engine.clone();
        let listen_addr = cfg.listen_addr.clone();
        let gateway_addr = runtime.block_on(async move {
            let listener = match tokio::net::TcpListener::bind(&listen_addr).await {
                Ok(l) => l,
                Err(_) => tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind gateway"),
            };
            let addr = listener.local_addr().expect("local_addr").to_string();
            let state = GatewayState {
                storage: gw_engine.storage.clone(),
                engine: Arc::new(EngineGatewayAdapter(gw_engine.clone())),
                mcp_server: gw_engine.mcp_server.clone(),
            };
            tokio::spawn(async move {
                let _ = axum::serve(listener, build_gateway_router(state)).await;
            });
            addr
        });

        Self::init_with_engine(runtime, engine, gateway_addr)
    }

    fn init_with_engine(
        runtime: Arc<Runtime>,
        engine: Arc<NomiBotEngine>,
        gateway_addr: String,
    ) -> Self {
        let saved_locale = engine
            .storage
            .get_meta(AUTH_LOCALE_META_KEY)
            .ok()
            .flatten()
            .map(|raw| AuthLocale::parse(&raw))
            .unwrap_or(AuthLocale::En);
        let saved_session = engine
            .storage
            .get_meta(AUTH_SESSION_META_KEY)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<AuthSession>(&raw).ok());
        let auth = AuthFlowState::new(saved_session, saved_locale);
        let permissions_done = engine
            .storage
            .get_meta(PERMISSIONS_COMPLETED_META_KEY)
            .ok()
            .flatten()
            .as_deref()
            == Some("1");
        let permissions = ComputerPermissionsState::new(permissions_done);
        let agent_setup_completed = engine
            .storage
            .get_meta(AGENT_SETUP_COMPLETED_META_KEY)
            .ok()
            .flatten()
            .as_deref()
            == Some("1");
        let default_cli_flavor = engine
            .storage
            .get_meta(DEFAULT_CLI_FLAVOR_META_KEY)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<AcpFlavor>(&raw).ok());
        let saved_agy_code = engine
            .storage
            .get_meta(ANTIGRAVITY_AUTH_CODE_META_KEY)
            .ok()
            .flatten()
            .filter(|raw| !raw.trim().is_empty());
        let antigravity_auth_code_saved = saved_agy_code.is_some();
        if let Some(code) = saved_agy_code {
            std::env::set_var("ANTIGRAVITY_AUTH_CODE", code);
        }

        let event_rx = engine.subscribe_events_rx();
        let live_rx = engine.subscribe_live_rx();
        let gw_display = gateway_addr.clone();

        let mut app = Self {
            runtime,
            engine,
            gateway_addr,
            auth,
            last_auth_countdown_sec: None,
            permissions,
            permissions_reopened_from_app: false,
            last_permissions_poll_ms: 0,
            agent_setup_completed,
            agent_setup_reopened_from_app: false,
            default_cli_flavor,
            antigravity_auth_code_saved,
            active_page: NavPage::ShowcaseSession,
            workspace_hub_tab: WorkspaceHubTab::Account,
            rail_open: true,
            rail_tab: RailTab::Crew,
            crew_filter: CrewFilter::All,
            studio_filter: StudioFilter::All,
            studio_projects: vec![
                StudioProjectSession {
                    id: "studio-video-launch".into(),
                    title: "Product Launch Reel".into(),
                    kind: StudioProjectKind::Video,
                    subtitle: "60s storyboard, voiceover & motion cuts".into(),
                    updated_label: "Today".into(),
                    agent_id: "atlas".into(),
                    thread_id: "studio-video-launch".into(),
                },
                StudioProjectSession {
                    id: "studio-deck-q3".into(),
                    title: "Q3 Strategy Deck".into(),
                    kind: StudioProjectKind::Presentation,
                    subtitle: "12-slide investor & roadmap narrative".into(),
                    updated_label: "Today".into(),
                    agent_id: "atlas".into(),
                    thread_id: "studio-deck-q3".into(),
                },
                StudioProjectSession {
                    id: "studio-code-app".into(),
                    title: "Workspace Web App".into(),
                    kind: StudioProjectKind::Code,
                    subtitle: "Full-stack app & automated test suite".into(),
                    updated_label: "Now".into(),
                    agent_id: "atlas".into(),
                    thread_id: "studio-code-app".into(),
                },
            ],
            selected_studio_project_id: None,
            active_plugin_tab: PluginTab::Tools,
            showcase_filter: "All".into(),
            inspector_open: false,
            dark_mode: true,
            command_palette_open: false,
            command_query: String::new(),
            model_picker_open: false,
            model_picker_provider: default_cli_flavor
                .map(ModelPickerProvider::Cli)
                .unwrap_or(ModelPickerProvider::Cli(AcpFlavor::Antigravity)),
            model_picker_apply_all: false,
            model_picker_cache: HashMap::new(),
            new_crew_dialog_open: false,
            new_crew_runtime: if default_cli_flavor.is_some() {
                AgentRuntimeKind::AcpCli
            } else {
                AgentRuntimeKind::Native
            },
            new_crew_acp_flavor: default_cli_flavor.unwrap_or(AcpFlavor::ClaudeCode),
            new_crew_shape: AgentShapeName::Cookie6,
            new_crew_tone: AgentTone::Tide,
            cli_subscriptions: detect_cli_subscriptions(),
            selected_provider_preset: ProviderKind::Anthropic,
            selected_agent_id: "atlas".into(),
            selected_channel_id: Some("launch-room".into()),
            selected_thread_id: None,
            overview: None,
            conversation: None,
            scout: None,
            workflows: None,
            plugins: None,
            memory: None,
            host_status: None,
            streaming_draft: String::new(),
            streaming_thinking: String::new(),
            status_banner: None,
            toast_message: None,
            sidebar_search: String::new(),
            expanded_reasoning: HashSet::new(),
            collapsed_files: HashSet::new(),
            expanded_shell_outputs: HashSet::new(),
            artifact_tabs: HashMap::new(),
            message_feedback: HashMap::new(),
            composer_attachments: Vec::new(),
            console_open: false,
            console_logs: vec![
                ConsoleLineView {
                    time: "boot".into(),
                    level: ConsoleLevel::Info,
                    text: "Starting local NomiBot engine & embedded host gateway…".into(),
                },
                ConsoleLineView {
                    time: "test".into(),
                    level: ConsoleLevel::Ok,
                    text: "13 passed; 0 failed; clippy 0 warnings".into(),
                },
                ConsoleLineView {
                    time: "info".into(),
                    level: ConsoleLevel::Info,
                    text: "large-video.mov skipped during text extraction".into(),
                },
                ConsoleLineView {
                    time: "ready".into(),
                    level: ConsoleLevel::Ok,
                    text: format!("Host gateway listening on http://{gw_display}"),
                },
            ],
            ds_tab: DsGalleryTab::Overview,
            demo_thinking_open: true,
            demo_console_open: false,
            demo_artifact_tab: ArtifactViewTab::Preview,
            demo_approval_state: ApprovalStatus::Pending,
            demo_selection_checked: vec![true, false, true],
            demo_selection_confirmed: false,
            demo_decision_pick: Some(0),
            demo_clarify_pick: Some("PDF summary".into()),
            demo_reminder_done: false,
            demo_plan_state: PlanRunState::Proposed,
            demo_voice_playing: false,
            demo_voice_transcript_open: true,
            demo_citations_open: true,
            demo_memory_open: true,
            demo_memory_undone: false,
            showcase_extra_messages: Vec::new(),
            showcase_visible_turns: SHOWCASE_PAGE_SIZE,
            chat_page_limit: CHAT_PAGE_SIZE,
            chat_has_more: false,
            last_mcp_grant_token: None,
            event_rx,
            live_rx,
        };
        app.refresh_all();
        app
    }

    #[cfg(test)]
    pub fn boot_for_test() -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("nomibot-desktop-test")
                .build()
                .expect("failed to build Tokio test runtime"),
        );
        let tmp = std::env::temp_dir().join(format!("nomibot-desktop-test-{}", uuid::Uuid::new_v4()));
        let cfg = EngineConfig {
            host_id: "host-desktop-test".into(),
            host_name: "Desktop Test Host".into(),
            data_dir: tmp,
            listen_addr: "127.0.0.1:0".into(),
        };
        let provider = Arc::new(nomibot_llm::FakeLlmProvider::from_texts(["Test reply from Nomi!"]));
        let engine = NomiBotEngine::open_in_memory_with_provider(cfg, provider)
            .expect("failed to open in-memory NomiBot engine");
        Self::init_with_engine(runtime, engine, "127.0.0.1:0".into())
    }

    #[cfg(test)]
    pub fn boot_for_test_at(data_dir: &std::path::Path) -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("nomibot-desktop-test")
                .build()
                .expect("failed to build Tokio test runtime"),
        );
        let cfg = EngineConfig {
            host_id: "host-desktop-test".into(),
            host_name: "Desktop Test Host".into(),
            data_dir: data_dir.to_path_buf(),
            listen_addr: "127.0.0.1:0".into(),
        };
        let engine = NomiBotEngine::open(cfg, InMemorySecretStore::new())
            .expect("failed to open persistent NomiBot engine");
        Self::init_with_engine(runtime, engine, "127.0.0.1:0".into())
    }

    pub fn persist_auth_session(&self) {
        match &self.auth.session {
            Some(session) => {
                if let Ok(json) = serde_json::to_string(session) {
                    let _ = self.engine.storage.set_meta(AUTH_SESSION_META_KEY, &json);
                }
            }
            None => {
                let _ = self.engine.storage.delete_meta(AUTH_SESSION_META_KEY);
            }
        }
    }

    pub fn persist_auth_locale(&self) {
        let _ = self
            .engine
            .storage
            .set_meta(AUTH_LOCALE_META_KEY, self.auth.locale.as_str());
    }

    pub fn complete_permissions_onboarding(&mut self) {
        self.permissions.completed = true;
        self.permissions.active_guide = None;
        self.permissions_reopened_from_app = false;
        let _ = self
            .engine
            .storage
            .set_meta(PERMISSIONS_COMPLETED_META_KEY, "1");
    }

    pub fn reopen_permissions_screen(&mut self) {
        self.permissions.refresh();
        self.permissions.completed = false;
        self.permissions_reopened_from_app = true;
    }

    pub fn refresh_permissions(&mut self) -> bool {
        self.permissions.refresh()
    }

    pub fn skip_agent_setup(&mut self) {
        self.agent_setup_completed = true;
        self.agent_setup_reopened_from_app = false;
        let _ = self
            .engine
            .storage
            .set_meta(AGENT_SETUP_COMPLETED_META_KEY, "1");
    }

    pub fn complete_agent_setup_with_provider(&mut self, flavor: AcpFlavor) {
        self.apply_cli_provider_to_crew(flavor);
        self.agent_setup_completed = true;
        self.agent_setup_reopened_from_app = false;
        let _ = self
            .engine
            .storage
            .set_meta(AGENT_SETUP_COMPLETED_META_KEY, "1");
    }

    pub fn apply_cli_provider_to_crew(&mut self, flavor: AcpFlavor) {
        self.default_cli_flavor = Some(flavor);
        self.new_crew_runtime = AgentRuntimeKind::AcpCli;
        self.new_crew_acp_flavor = flavor;
        if let Ok(raw) = serde_json::to_string(&flavor) {
            let _ = self
                .engine
                .storage
                .set_meta(DEFAULT_CLI_FLAVOR_META_KEY, &raw);
        }

        let default_model = self
            .engine
            .storage
            .get_meta(SESSION_MODEL_SELECTION_META_KEY)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .filter(|v| {
                v.get("provider_kind").and_then(|x| x.as_str()) == Some("cli")
                    && v.get("flavor")
                        .and_then(|x| serde_json::from_value::<AcpFlavor>(x.clone()).ok())
                        == Some(flavor)
            })
            .and_then(|v| v.get("model_id").and_then(|x| x.as_str()).map(str::to_owned))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                subscription_specs()
                    .iter()
                    .find(|s| s.flavor == flavor)
                    .map(|s| s.default_model.to_owned())
                    .unwrap_or_else(|| "default".to_owned())
            });
        let label = subscription_specs()
            .iter()
            .find(|s| s.flavor == flavor)
            .map(|s| s.label)
            .unwrap_or_else(|| subscription_crew_defaults(flavor).0);

        let agent_ids: Vec<String> = self
            .overview
            .as_ref()
            .map(|o| o.agents.iter().map(|a| a.agent.id.clone()).collect())
            .unwrap_or_default();

        for agent_id in &agent_ids {
            let _ = self.dispatch(Command::UpdateAgent {
                agent_id: agent_id.clone(),
                patch: AgentPatch {
                    runtime_kind: Some(AgentRuntimeKind::AcpCli),
                    acp_flavor: Some(flavor),
                    model_id: Some(default_model.clone()),
                    ..Default::default()
                },
            });
        }

        self.active_page = NavPage::Chats;
        self.reset_chat_pagination();
        self.refresh_all();
        self.toast_message = Some(format!(
            "Connected {label} to your crew ({} members)",
            agent_ids.len()
        ));
    }

    pub fn set_agent_provider(&mut self, agent_id: &str, flavor: Option<AcpFlavor>) {
        let patch = match flavor {
            Some(fl) => {
                let default_model = subscription_specs()
                    .iter()
                    .find(|s| s.flavor == fl)
                    .map(|s| s.default_model.to_owned())
                    .unwrap_or_else(|| "default".to_owned());
                AgentPatch {
                    runtime_kind: Some(AgentRuntimeKind::AcpCli),
                    acp_flavor: Some(fl),
                    model_id: Some(default_model),
                    ..Default::default()
                }
            }
            None => AgentPatch {
                runtime_kind: Some(AgentRuntimeKind::Native),
                ..Default::default()
            },
        };
        if self
            .dispatch(Command::UpdateAgent {
                agent_id: agent_id.to_owned(),
                patch,
            })
            .is_ok()
        {
            let label = flavor
                .map(|fl| {
                    subscription_specs()
                        .iter()
                        .find(|s| s.flavor == fl)
                        .map(|s| s.label)
                        .unwrap_or_else(|| subscription_crew_defaults(fl).0)
                })
                .unwrap_or("Native API");
            self.toast_message = Some(format!("Switched crew member to {label}"));
        }
    }

    fn update_agent(&mut self, agent_id: &str, patch: AgentPatch) -> bool {
        self.dispatch(Command::UpdateAgent { agent_id: agent_id.to_owned(), patch }).is_ok()
    }

    fn agent_name(&self, agent_id: &str) -> String {
        self.overview
            .iter()
            .flat_map(|o| &o.agents)
            .find(|a| a.agent.id == agent_id)
            .map(|a| a.agent.name.clone())
            .unwrap_or_else(|| "Crew member".into())
    }

    fn own_folder_root(&self) -> std::path::PathBuf {
        self.engine.config.data_dir.join("workspaces")
    }

    pub fn project_folder_name(&self) -> Option<String> {
        let folder = std::path::Path::new(&self.selected_agent()?.agent.workspace_dir);
        if folder.starts_with(self.own_folder_root()) {
            return None;
        }
        Some(folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned())
    }

    pub fn set_project_folder(&mut self, agent_id: &str, folder: &std::path::Path) {
        let patch = AgentPatch {
            workspace_dir: Some(folder.to_string_lossy().into_owned()),
            ..Default::default()
        };
        if self.update_agent(agent_id, patch) {
            let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy();
            self.toast_message = Some(format!("{} now works in {name}", self.agent_name(agent_id)));
        }
    }

    pub fn clear_project_folder(&mut self, agent_id: &str) {
        let folder = self.own_folder_root().join(agent_id);
        let _ = std::fs::create_dir_all(&folder);
        let patch = AgentPatch {
            workspace_dir: Some(folder.to_string_lossy().into_owned()),
            ..Default::default()
        };
        if self.update_agent(agent_id, patch) {
            self.toast_message =
                Some(format!("{} now works in its own folder", self.agent_name(agent_id)));
        }
    }

    pub fn set_agent_permission(&mut self, agent_id: &str, level: PermissionLevel) {
        self.update_agent(
            agent_id,
            AgentPatch { permission_level: Some(level), ..Default::default() },
        );
    }

    pub fn reopen_agent_setup_screen(&mut self) {
        self.cli_subscriptions = detect_cli_subscriptions();
        self.agent_setup_completed = false;
        self.agent_setup_reopened_from_app = true;
    }

    pub fn open_workspace_hub(&mut self, tab: WorkspaceHubTab) {
        self.workspace_hub_tab = tab;
        self.active_page = NavPage::WorkspaceHub;
        self.refresh_all();
    }

    pub fn filtered_studio_projects(&self) -> Vec<StudioProjectSession> {
        let q = self.sidebar_search.trim().to_lowercase();
        self.studio_projects
            .iter()
            .filter(|p| {
                let matches_kind = match self.studio_filter {
                    StudioFilter::All => true,
                    StudioFilter::Video => p.kind == StudioProjectKind::Video,
                    StudioFilter::Presentation => p.kind == StudioProjectKind::Presentation,
                    StudioFilter::Code => p.kind == StudioProjectKind::Code,
                };
                let matches_q = q.is_empty()
                    || p.title.to_lowercase().contains(&q)
                    || p.subtitle.to_lowercase().contains(&q)
                    || p.kind.label().to_lowercase().contains(&q);
                matches_kind && matches_q
            })
            .cloned()
            .collect()
    }

    pub fn create_studio_project(&mut self, kind: StudioProjectKind, title: &str) {
        let id = format!("studio-{}", uuid::Uuid::new_v4());
        let clean_title = if title.trim().is_empty() {
            match kind {
                StudioProjectKind::Video => "Untitled Video",
                StudioProjectKind::Presentation => "Untitled Presentation",
                StudioProjectKind::Code => "Untitled Code Project",
            }
            .to_owned()
        } else {
            title.trim().to_owned()
        };
        let subtitle = match kind {
            StudioProjectKind::Video => "Storyboard, script & video production".into(),
            StudioProjectKind::Presentation => "Slides, narrative & visual layout".into(),
            StudioProjectKind::Code => "Codebase, architecture & tests".into(),
        };
        let project = StudioProjectSession {
            id: id.clone(),
            title: clean_title.clone(),
            kind,
            subtitle,
            updated_label: "Just now".into(),
            agent_id: self.selected_agent_id.clone(),
            thread_id: id.clone(),
        };
        self.studio_projects.insert(0, project);
        self.open_studio_project(&id);
        self.toast_message = Some(format!("Created {} project: {clean_title}", kind.label()));
    }

    pub fn open_studio_project(&mut self, project_id: &str) {
        if let Some(p) = self
            .studio_projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        {
            self.selected_studio_project_id = Some(p.id);
            self.selected_agent_id = p.agent_id;
            self.selected_thread_id = Some(p.thread_id);
            self.active_page = NavPage::Chats;
            self.reset_chat_pagination();
            self.refresh_all();
        }
    }

    pub fn save_antigravity_auth_code(&mut self, raw_code: &str) -> bool {
        let trimmed = raw_code.trim();
        if trimmed.is_empty() {
            self.status_banner = Some("Paste the Antigravity auth code first.".into());
            return false;
        }
        let _ = self
            .engine
            .storage
            .set_meta(ANTIGRAVITY_AUTH_CODE_META_KEY, trimmed);
        std::env::set_var("ANTIGRAVITY_AUTH_CODE", trimmed);
        self.antigravity_auth_code_saved = true;
        self.cli_subscriptions = detect_cli_subscriptions();
        self.status_banner = None;
        self.toast_message = Some("Saved Antigravity auth code — ready for your crew.".into());
        true
    }

    pub fn clear_antigravity_auth_code(&mut self) {
        let _ = self
            .engine
            .storage
            .delete_meta(ANTIGRAVITY_AUTH_CODE_META_KEY);
        std::env::remove_var("ANTIGRAVITY_AUTH_CODE");
        self.antigravity_auth_code_saved = false;
        self.cli_subscriptions = detect_cli_subscriptions();
        self.toast_message = Some("Cleared saved Antigravity auth code.".into());
    }

    pub fn active_model_picker_provider(&self) -> ModelPickerProvider {
        if let Some(a) = self.selected_agent() {
            if a.agent.runtime_kind == AgentRuntimeKind::AcpCli {
                if let Some(fl) = a.agent.acp_flavor {
                    return ModelPickerProvider::Cli(fl);
                }
            }
            return match a.agent.provider_id.as_str() {
                "anthropic" => ModelPickerProvider::Api(ProviderKind::Anthropic),
                "openai" => ModelPickerProvider::Api(ProviderKind::OpenAiCompatible),
                "gemini" => ModelPickerProvider::Api(ProviderKind::Gemini),
                "deepseek" => ModelPickerProvider::Api(ProviderKind::DeepSeek),
                _ => ModelPickerProvider::Api(ProviderKind::Ollama),
            };
        }
        self.default_cli_flavor
            .map(ModelPickerProvider::Cli)
            .unwrap_or(ModelPickerProvider::Cli(AcpFlavor::Antigravity))
    }

    pub fn open_model_picker(&mut self) {
        self.model_picker_provider = self.active_model_picker_provider();
        self.model_picker_open = true;
    }

    pub fn api_provider_fetch_params(&self, kind: ProviderKind) -> (String, Option<String>) {
        let preset = provider_preset_defaults(kind);
        let saved = self
            .plugins
            .as_ref()
            .and_then(|p| p.providers.iter().find(|cfg| cfg.kind == kind));
        let base_url = saved
            .map(|cfg| cfg.base_url.clone())
            .unwrap_or_else(|| preset.base_url.to_owned());
        let api_key = saved
            .and_then(|cfg| {
                cfg.api_key_inline.clone().or_else(|| {
                    cfg.api_key_secret
                        .as_deref()
                        .and_then(|k| self.engine.secrets.read(k))
                })
            })
            .or_else(|| {
                preset
                    .secret_key
                    .and_then(|k| self.engine.secrets.read(k))
            });
        (base_url, api_key)
    }

    pub fn apply_model_picker_selection(
        &mut self,
        provider: ModelPickerProvider,
        model_id: &str,
        apply_to_all: bool,
    ) {
        let target_ids: Vec<String> = if apply_to_all {
            self.overview
                .as_ref()
                .map(|o| o.agents.iter().map(|a| a.agent.id.clone()).collect())
                .unwrap_or_default()
        } else {
            vec![self.selected_agent_id.clone()]
        };

        let patch = match provider {
            ModelPickerProvider::Cli(fl) => {
                self.default_cli_flavor = Some(fl);
                self.new_crew_runtime = AgentRuntimeKind::AcpCli;
                self.new_crew_acp_flavor = fl;
                if let Ok(raw) = serde_json::to_string(&fl) {
                    let _ = self
                        .engine
                        .storage
                        .set_meta(DEFAULT_CLI_FLAVOR_META_KEY, &raw);
                }
                let _ = self.engine.storage.set_meta(
                    SESSION_MODEL_SELECTION_META_KEY,
                    &json!({
                        "provider_kind": "cli",
                        "flavor": fl,
                        "model_id": model_id,
                    })
                    .to_string(),
                );
                AgentPatch {
                    runtime_kind: Some(AgentRuntimeKind::AcpCli),
                    acp_flavor: Some(fl),
                    model_id: Some(model_id.to_owned()),
                    ..Default::default()
                }
            }
            ModelPickerProvider::Api(kind) => {
                let preset = provider_preset_defaults(kind);
                let _ = self.engine.storage.set_meta(
                    SESSION_MODEL_SELECTION_META_KEY,
                    &json!({
                        "provider_kind": "api",
                        "provider_id": preset.id,
                        "model_id": model_id,
                    })
                    .to_string(),
                );
                AgentPatch {
                    runtime_kind: Some(AgentRuntimeKind::Native),
                    provider_id: Some(preset.id.to_owned()),
                    model_id: Some(model_id.to_owned()),
                    ..Default::default()
                }
            }
        };

        for id in &target_ids {
            let _ = self.dispatch(Command::UpdateAgent {
                agent_id: id.clone(),
                patch: patch.clone(),
            });
        }

        self.model_picker_provider = provider;
        self.model_picker_open = false;
        self.refresh_all();
        let scope = if apply_to_all {
            format!("all {} crew members", target_ids.len())
        } else {
            self.selected_agent()
                .map(|a| a.agent.name.clone())
                .unwrap_or_else(|| "crew".into())
        };
        self.toast_message = Some(format!(
            "Set {scope} to {} · {model_id}",
            provider.label()
        ));
    }

    pub fn drain_streams(&mut self) -> bool {
        let mut dirty = false;
        let mut auth_tick = false;

        if !self.auth.is_authenticated() && self.auth.step == AuthStep::VerifyCode {
            let secs = self.auth.resend_seconds_remaining(current_time_ms());
            if self.last_auth_countdown_sec != Some(secs) {
                self.last_auth_countdown_sec = Some(secs);
                auth_tick = true;
            }
        }
        if self.auth.is_authenticated()
            && (!self.permissions.completed || self.permissions.active_guide.is_some())
        {
            let now = current_time_ms();
            if now.saturating_sub(self.last_permissions_poll_ms) >= 1000 {
                self.last_permissions_poll_ms = now;
                if self.permissions.refresh() {
                    auth_tick = true;
                }
            }
        }

        while let Ok(env) = self.event_rx.try_recv() {
            dirty = true;
            if matches!(env.event, DomainEvent::MessagePosted { .. }) {
                self.streaming_draft.clear();
                self.streaming_thinking.clear();
            }
        }
        while let Ok(note) = self.live_rx.try_recv() {
            dirty = true;
            match note {
                LiveNotification::TextDelta {
                    conversation_id,
                    delta,
                    ..
                } => {
                    if self.active_conversation_id() == conversation_id {
                        self.streaming_draft.push_str(&delta);
                    }
                }
                LiveNotification::ThinkingDelta {
                    conversation_id,
                    delta,
                    ..
                } => {
                    if self.active_conversation_id() == conversation_id {
                        self.streaming_thinking.push_str(&delta);
                    }
                }
                LiveNotification::FollowUpAlert { title, .. } => {
                    self.status_banner = Some(format!("Scout: {title}"));
                }
                _ => {}
            }
        }
        if dirty {
            self.refresh_all();
        }
        dirty || auth_tick
    }

    pub fn active_conversation_id(&self) -> String {
        if self.active_page == NavPage::Channels {
            self.selected_channel_id
                .clone()
                .unwrap_or_else(|| "launch-room".into())
        } else {
            self.selected_agent_id.clone()
        }
    }

    pub fn refresh_all(&mut self) {
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::WorkspaceOverview) {
            if let SnapshotData::WorkspaceOverview(s) = r.data {
                if !s.agents.iter().any(|a| a.agent.id == self.selected_agent_id) {
                    if let Some(first) = s.agents.first() {
                        self.selected_agent_id = first.agent.id.clone();
                    }
                }
                if self.selected_channel_id.is_none() {
                    self.selected_channel_id = s.channels.first().map(|c| c.id.clone());
                }
                self.overview = Some(s);
            }
        }
        let conv_id = self.active_conversation_id();
        let fetch_limit = (self.chat_page_limit + 1) as u32;
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::Conversation {
            conversation_id: conv_id,
            thread_id: if self.active_page == NavPage::Channels {
                None
            } else {
                self.selected_thread_id.clone()
            },
            limit: Some(fetch_limit),
        }) {
            if let SnapshotData::Conversation(mut c) = r.data {
                if c.messages.len() > self.chat_page_limit {
                    self.chat_has_more = true;
                    let excess = c.messages.len() - self.chat_page_limit;
                    c.messages.drain(0..excess);
                } else {
                    self.chat_has_more = false;
                }
                self.conversation = Some(c);
            }
        }
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::ScoutDashboard) {
            if let SnapshotData::ScoutDashboard(s) = r.data {
                self.scout = Some(s);
            }
        }
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::WorkflowList) {
            if let SnapshotData::WorkflowList(w) = r.data {
                self.workflows = Some(w);
            }
        }
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::PluginsStudio) {
            if let SnapshotData::PluginsStudio(p) = r.data {
                self.plugins = Some(p);
            }
        }
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::MemoryExplorer {
            query: None,
            scope_id: None,
        }) {
            if let SnapshotData::MemoryExplorer(m) = r.data {
                self.memory = Some(m);
            }
        }
        if let Ok(r) = self.engine.query_snapshot(SnapshotQuery::HostStatus) {
            if let SnapshotData::HostStatus(mut h) = r.data {
                h.listen_addr = self.gateway_addr.clone();
                self.host_status = Some(h);
            }
        }
    }

    pub fn dispatch(&mut self, command: Command) -> Result<CommandOutcome, CoreError> {
        let env = CommandEnvelope {
            schema_version: 1,
            command_id: uuid::Uuid::new_v4().to_string(),
            issued_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            host_id: Some(self.engine.config.host_id.clone()),
            command,
        };
        let eng = self.engine.clone();
        let res = self.runtime.block_on(async move { eng.dispatch_command(env).await });
        match &res {
            Ok(_) => {
                self.status_banner = None;
                self.push_console(ConsoleLevel::Ok, "Command completed.");
            }
            Err(e) => {
                let msg = e.user_message().to_owned();
                self.status_banner = Some(msg.clone());
                self.push_console(ConsoleLevel::Err, msg);
            }
        }
        self.refresh_all();
        res
    }

    pub fn push_console(&mut self, level: ConsoleLevel, text: impl Into<String>) {
        let idx = self.console_logs.len() + 1;
        self.console_logs.push(ConsoleLineView {
            time: format!("#{idx:02}"),
            level,
            text: text.into(),
        });
        if self.console_logs.len() > 80 {
            let drain = self.console_logs.len() - 80;
            self.console_logs.drain(0..drain);
        }
    }

    pub fn add_file_attachments(&mut self, paths: Vec<std::path::PathBuf>) {
        let mut added = 0usize;
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_owned();
            let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let detail = format!("{} · Ready", format_byte_size(size_bytes));
            self.composer_attachments.push(ComposerAttachment {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                detail,
                path,
                size_bytes,
                status: FileChipStatus::Ready,
            });
            added += 1;
        }
        if added > 0 {
            self.toast_message = Some(if added == 1 {
                "Attached 1 file".into()
            } else {
                format!("Attached {added} files")
            });
        }
    }

    pub fn remove_attachment(&mut self, id: &str) {
        self.composer_attachments.retain(|a| a.id != id);
    }

    pub fn toggle_shell_output(&mut self, key: String) {
        if !self.expanded_shell_outputs.remove(&key) {
            self.expanded_shell_outputs.insert(key);
        }
    }

    pub fn toggle_diff_file(&mut self, key: String) {
        if !self.collapsed_files.remove(&key) {
            self.collapsed_files.insert(key);
        }
    }

    pub fn set_message_feedback(&mut self, msg_id: String, up: bool) {
        if self.message_feedback.get(&msg_id).copied() == Some(up) {
            self.message_feedback.remove(&msg_id);
        } else {
            self.message_feedback.insert(msg_id, up);
        }
    }

    pub fn toggle_console(&mut self) {
        toggle_exclusive_panel(&mut self.console_open, &mut self.inspector_open);
    }

    pub fn toggle_inspector(&mut self) {
        toggle_exclusive_panel(&mut self.inspector_open, &mut self.console_open);
    }

    pub fn clear_console(&mut self) {
        self.console_logs.clear();
    }

    pub fn load_more_chat_messages(&mut self) {
        self.chat_page_limit += CHAT_PAGE_SIZE;
        self.refresh_all();
    }

    pub fn reset_chat_pagination(&mut self) {
        self.chat_page_limit = CHAT_PAGE_SIZE;
        self.chat_has_more = false;
    }

    pub fn showcase_total_turns(&self) -> usize {
        5 + self.showcase_extra_messages.len()
    }

    pub fn load_more_showcase_turns(&mut self) {
        self.showcase_visible_turns =
            advance_page_window(self.showcase_visible_turns, SHOWCASE_PAGE_SIZE, self.showcase_total_turns());
    }

    pub fn show_all_showcase_turns(&mut self) {
        self.showcase_visible_turns = self.showcase_total_turns();
    }

    pub fn send_chat_message(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.active_page == NavPage::Home {
            self.active_page = NavPage::Chats;
        }
        let target = if self.active_page == NavPage::Channels {
            ConversationTarget::Channel {
                channel_id: self
                    .selected_channel_id
                    .clone()
                    .unwrap_or_else(|| "launch-room".into()),
            }
        } else {
            ConversationTarget::Agent {
                agent_id: self.selected_agent_id.clone(),
                thread_id: self.selected_thread_id.clone(),
            }
        };
        let drained: Vec<ComposerAttachment> = std::mem::take(&mut self.composer_attachments);
        let context_refs: Vec<ContextRef> = drained
            .iter()
            .map(|a| ContextRef {
                provider_id: "file".into(),
                uri: a.path.display().to_string(),
                label: a.name.clone(),
            })
            .collect();
        let attachments: Vec<AttachmentRef> = drained
            .into_iter()
            .map(|a| AttachmentRef {
                id: a.id,
                name: a.name,
                mime_type: "application/octet-stream".into(),
                path: Some(a.path.display().to_string()),
                size_bytes: a.size_bytes,
            })
            .collect();
        let _ = self.dispatch(Command::SendMessage {
            target,
            text: trimmed.to_owned(),
            attachments,
            skill_tags: extract_skill_tags(trimmed),
            context_refs,
        });
    }

    pub fn create_crew_member(
        &mut self,
        name: &str,
        title: &str,
        runtime_kind: AgentRuntimeKind,
        acp_flavor: AcpFlavor,
        shape: AgentShapeName,
        tone: AgentTone,
    ) {
        let clean_name = if name.trim().is_empty() {
            if runtime_kind == AgentRuntimeKind::AcpCli {
                subscription_crew_defaults(acp_flavor).0.to_owned()
            } else {
                shape.label().to_owned()
            }
        } else {
            name.trim().to_owned()
        };
        let clean_title = if title.trim().is_empty() {
            if runtime_kind == AgentRuntimeKind::AcpCli {
                subscription_crew_defaults(acp_flavor).1.to_owned()
            } else {
                "Custom Specialist".to_owned()
            }
        } else {
            title.trim().to_owned()
        };
        let default_model = if runtime_kind == AgentRuntimeKind::AcpCli {
            subscription_specs()
                .iter()
                .find(|s| s.flavor == acp_flavor)
                .map(|s| s.default_model.to_owned())
                .unwrap_or_else(|| "default".into())
        } else {
            "llama3.2".into()
        };
        let avatar_seed = format!("{}:{}", shape.slug(), tone.slug());
        if let Ok(out) = self.dispatch(Command::CreateAgent {
            draft: AgentDraft {
                name: clean_name.clone(),
                title: clean_title,
                avatar_seed,
                accent_color: tone.body_hex().to_owned(),
                system_soul: format!(
                    "You are {clean_name}, a calm local-first NomiBot crew member. Break work into clear steps, use tools directly, and keep replies concise."
                ),
                base_soul_id: None,
                workspace_dir: None,
                runtime_kind,
                acp_flavor: (runtime_kind == AgentRuntimeKind::AcpCli).then_some(acp_flavor),
                acp_command: None,
                provider_id: Some("ollama".into()),
                model_id: Some(default_model),
                permission_level: PermissionLevel::Confined,
                uses_memory: true,
                enabled_tools: vec![],
                enabled_mcp_servers: vec![],
            },
        }) {
            if let CommandResult::Created { id } = out.result {
                self.selected_agent_id = id;
                self.selected_thread_id = None;
                self.active_page = NavPage::Chats;
                self.reset_chat_pagination();
                self.new_crew_dialog_open = false;
                self.toast_message = Some(format!("Added {clean_name} to your crew"));
                self.refresh_all();
            }
        }
    }

    pub fn refresh_cli_subscriptions(&mut self) {
        self.cli_subscriptions = detect_cli_subscriptions();
        self.toast_message = Some("Checked installed subscription CLIs".into());
    }

    pub fn connect_subscription_crew(&mut self, flavor: AcpFlavor) {
        self.apply_cli_provider_to_crew(flavor);
    }

    pub fn launch_cli_login(&mut self, login_cmd: &str) {
        #[cfg(target_os = "macos")]
        {
            let escaped = login_cmd.replace('\\', "\\\\").replace('"', "\\\"");
            let script = format!("tell application \"Terminal\" to do script \"{escaped}\"");
            let res = std::process::Command::new("osascript")
                .args(["-e", &script, "-e", "tell application \"Terminal\" to activate"])
                .spawn();
            match res {
                Ok(_) => {
                    self.toast_message = Some(format!("Opened Terminal to run `{login_cmd}`"));
                }
                Err(_) => {
                    self.status_banner =
                        Some(format!("Open your terminal and run `{login_cmd}` to sign in."));
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.toast_message = Some(format!("Run `{login_cmd}` in your terminal to sign in."));
        }
    }

    pub fn save_api_provider(&mut self, kind: ProviderKind, model: &str, api_key: &str) {
        let preset = provider_preset_defaults(kind);
        let default_model = if model.trim().is_empty() {
            preset.default_model.to_owned()
        } else {
            model.trim().to_owned()
        };
        let key_trimmed = api_key.trim();
        let api_key_inline = if preset.secret_key.is_some() && !key_trimmed.is_empty() {
            Some(key_trimmed.to_owned())
        } else {
            None
        };
        let provider = ProviderConfig {
            id: preset.id.to_owned(),
            label: preset.label.to_owned(),
            kind,
            base_url: preset.base_url.to_owned(),
            default_model,
            api_key_secret: preset.secret_key.map(str::to_owned),
            api_key_inline,
            enabled: true,
        };
        if self.dispatch(Command::UpsertProvider { provider }).is_ok() {
            self.toast_message = Some(format!("Saved {} provider", preset.label));
            self.cli_subscriptions = detect_cli_subscriptions();
        }
    }

    pub fn create_sample_workflow(&mut self) {
        let agent_id = self.selected_agent_id.clone();
        let count = self
            .workflows
            .as_ref()
            .map(|w| w.workflows.len() + 1)
            .unwrap_or(1);
        let wf_id = uuid::Uuid::new_v4().to_string();
        let t_id = format!("n-trigger-{count}");
        let a_id = format!("n-agent-{count}");
        let o_id = format!("n-out-{count}");
        let graph = WorkflowGraph {
            id: wf_id,
            name: format!("Daily Digest {count}"),
            description: "Summarizes workspace updates and posts a concise briefing.".into(),
            revision: 1,
            nodes: vec![
                WorkflowNode {
                    id: t_id.clone(),
                    label: "Manual Trigger".into(),
                    kind: WorkflowNodeKind::Trigger,
                    agent_id: None,
                    prompt: None,
                    condition_expr: None,
                    config: json!({}),
                    x: 80.0,
                    y: 120.0,
                },
                WorkflowNode {
                    id: a_id.clone(),
                    label: "Summarize Changes".into(),
                    kind: WorkflowNodeKind::Agent,
                    agent_id: Some(agent_id),
                    prompt: Some("Summarize today's highlights in three crisp bullets.".into()),
                    condition_expr: None,
                    config: json!({}),
                    x: 320.0,
                    y: 120.0,
                },
                WorkflowNode {
                    id: o_id.clone(),
                    label: "Post Summary".into(),
                    kind: WorkflowNodeKind::Output,
                    agent_id: None,
                    prompt: None,
                    condition_expr: None,
                    config: json!({}),
                    x: 560.0,
                    y: 120.0,
                },
            ],
            edges: vec![
                WorkflowEdge {
                    id: format!("e1-{count}"),
                    from_node: t_id,
                    to_node: a_id.clone(),
                    branch: None,
                },
                WorkflowEdge {
                    id: format!("e2-{count}"),
                    from_node: a_id,
                    to_node: o_id,
                    branch: None,
                },
            ],
            max_loop_iterations: 3,
        };
        if self
            .dispatch(Command::SaveWorkflow {
                graph,
                expected_revision: None,
            })
            .is_ok()
        {
            self.toast_message = Some(format!("Saved workflow Daily Digest {count}"));
        }
    }

    pub fn filtered_agents(&self) -> Vec<AgentStatusSummary> {
        let q = self.sidebar_search.trim().to_lowercase();
        let Some(ov) = &self.overview else {
            return Vec::new();
        };
        ov.agents
            .iter()
            .filter(|a| {
                let matches_query = q.is_empty()
                    || a.agent.name.to_lowercase().contains(&q)
                    || a.agent.title.to_lowercase().contains(&q)
                    || a.agent.model_id.to_lowercase().contains(&q);
                let matches_filter = match self.crew_filter {
                    CrewFilter::All => true,
                    CrewFilter::Unread => {
                        a.pending_approvals > 0
                            || matches!(
                                a.phase,
                                AgentPhase::WaitingApproval | AgentPhase::WaitingAnswer
                            )
                            || a.queued_count > 0
                    }
                };
                matches_query && matches_filter
            })
            .cloned()
            .collect()
    }

    pub fn filtered_channels(&self) -> Vec<ChannelView> {
        let q = self.sidebar_search.trim().to_lowercase();
        let Some(ov) = &self.overview else {
            return Vec::new();
        };
        ov.channels
            .iter()
            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
            .cloned()
            .collect()
    }

    pub fn needs_you_count(&self) -> u32 {
        let Some(ov) = &self.overview else {
            return 0;
        };
        let agent_needs: u32 = ov
            .agents
            .iter()
            .filter(|a| {
                a.pending_approvals > 0
                    || matches!(
                        a.phase,
                        AgentPhase::WaitingApproval | AgentPhase::WaitingAnswer
                    )
            })
            .count() as u32;
        agent_needs + ov.scout_today_count
    }

    pub fn toggle_reasoning(&mut self, block_key: String) {
        if !self.expanded_reasoning.remove(&block_key) {
            self.expanded_reasoning.insert(block_key);
        }
    }

    pub fn create_sample_http_tool(&mut self, name: &str, url: &str) {
        if name.trim().is_empty() || url.trim().is_empty() {
            self.status_banner = Some("Enter both a tool name and an endpoint URL.".into());
            return;
        }
        let _ = self.dispatch(Command::UpsertCustomTool {
            manifest: CustomToolManifest {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.trim().to_owned(),
                description: format!("Declarative HTTP tool calling {url}"),
                kind: CustomToolKind::Http,
                input_schema: json!({"type":"object","properties":{"query":{"type":"string"}}}),
                read_only: true,
                destructive: false,
                method: Some("GET".into()),
                url_template: Some(url.trim().to_owned()),
                headers: HashMap::new(),
                body_template: None,
                output_pointer: None,
                wasm_path: None,
                wasm_export: None,
                command: None,
                args: vec![],
                enabled: true,
            },
        });
        self.toast_message = Some(format!("Added tool {}", name.trim()));
    }

    pub fn create_mcp_grant(&mut self, client_name: &str) {
        if let Ok(out) = self.dispatch(Command::UpsertMcpServerGrant {
            grant: IncomingMcpGrant {
                id: uuid::Uuid::new_v4().to_string(),
                client_name: client_name.to_owned(),
                token_hash: None,
                preset: McpGrantPreset::RequestWork,
                allowed_agent_ids: vec![self.selected_agent_id.clone()],
                allowed_workflow_ids: vec![],
                daily_call_limit: 200,
                calls_used_today: 0,
                revoked: false,
                created_at_ms: 0,
            },
        }) {
            if let CommandResult::ExportedJson { payload } = out.result {
                self.last_mcp_grant_token = payload
                    .get("token")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
                self.toast_message = Some("Created MCP bearer token".into());
            }
        }
    }

    pub fn selected_agent(&self) -> Option<&AgentStatusSummary> {
        self.overview
            .as_ref()?
            .agents
            .iter()
            .find(|a| a.agent.id == self.selected_agent_id)
    }

    pub fn selected_crew_id(&self) -> CrewId {
        self.selected_agent()
            .map(|a| CrewId::from_agent(&a.agent.id, &a.agent.avatar_seed))
            .unwrap_or(CrewId::Nomi)
    }

    pub fn selected_agent_look(&self) -> (AgentShapeName, AgentTone) {
        self.selected_agent()
            .map(|a| resolve_agent_look(&a.agent.id, &a.agent.avatar_seed))
            .unwrap_or((AgentShapeName::Cookie9, AgentTone::Glow))
    }
}

pub fn permission_hint(
    runtime: AgentRuntimeKind,
    flavor: Option<AcpFlavor>,
    level: PermissionLevel,
) -> &'static str {
    let is_cli = runtime == AgentRuntimeKind::AcpCli;
    if is_cli && !flavor.is_some_and(cli_follows_permission_level) {
        return "This CLI uses its own permission settings.";
    }
    match (level, is_cli) {
        (PermissionLevel::Ask, true) => "Reads the project and suggests a plan without changing files.",
        (PermissionLevel::Ask, false) => "Asks before changing files or running commands.",
        (PermissionLevel::Confined, true) => {
            "Edits files in the project folder. The CLI's own rules decide the rest."
        }
        (PermissionLevel::Confined, false) => {
            "Edits files in the project folder. Asks before running commands."
        }
        (PermissionLevel::FullAccess, _) => {
            "Edits any file and runs any command without asking."
        }
    }
}

fn toggle_exclusive_panel(target: &mut bool, other: &mut bool) {
    let next = !*target;
    *target = next;
    if next {
        *other = false;
    }
}

fn advance_page_window(current: usize, page_size: usize, total: usize) -> usize {
    current.saturating_add(page_size).min(total)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub default_model: &'static str,
    pub secret_key: Option<&'static str>,
}

pub fn provider_preset_defaults(kind: ProviderKind) -> ProviderPreset {
    match kind {
        ProviderKind::Anthropic => ProviderPreset {
            id: "anthropic",
            label: "Anthropic",
            base_url: "https://api.anthropic.com",
            default_model: "claude-sonnet-4-20250514",
            secret_key: Some("ANTHROPIC_API_KEY"),
        },
        ProviderKind::Gemini => ProviderPreset {
            id: "gemini",
            label: "Google Gemini",
            base_url: "https://generativelanguage.googleapis.com",
            default_model: "gemini-2.5-pro",
            secret_key: Some("GEMINI_API_KEY"),
        },
        ProviderKind::OpenRouter => ProviderPreset {
            id: "openrouter",
            label: "OpenRouter",
            base_url: "https://openrouter.ai/api/v1",
            default_model: "anthropic/claude-sonnet-4",
            secret_key: Some("OPENROUTER_API_KEY"),
        },
        ProviderKind::DeepSeek => ProviderPreset {
            id: "deepseek",
            label: "DeepSeek",
            base_url: "https://api.deepseek.com/v1",
            default_model: "deepseek-chat",
            secret_key: Some("DEEPSEEK_API_KEY"),
        },
        ProviderKind::Ollama => ProviderPreset {
            id: "ollama",
            label: "Ollama (Local)",
            base_url: "http://127.0.0.1:11434/v1",
            default_model: "llama3.2",
            secret_key: None,
        },
        _ => ProviderPreset {
            id: "openai",
            label: "OpenAI",
            base_url: "https://api.openai.com/v1",
            default_model: "gpt-4.1",
            secret_key: Some("OPENAI_API_KEY"),
        },
    }
}

fn format_byte_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{bytes} B")
    }
}

pub fn subscription_crew_defaults(
    flavor: AcpFlavor,
) -> (&'static str, &'static str, AgentShapeName, AgentTone) {
    match flavor {
        AcpFlavor::ClaudeCode => (
            "Claude",
            "Claude subscription via official CLI",
            AgentShapeName::Sunny8,
            AgentTone::Ember,
        ),
        AcpFlavor::Codex => (
            "Codex",
            "ChatGPT / Codex subscription via official CLI",
            AgentShapeName::Cookie9,
            AgentTone::Glow,
        ),
        AcpFlavor::GeminiCli => (
            "Gemini",
            "Google Gemini subscription via official CLI",
            AgentShapeName::Clover4,
            AgentTone::Sky,
        ),
        AcpFlavor::OpenCode => (
            "OpenCode",
            "OpenCode CLI workspace crew",
            AgentShapeName::Cookie6,
            AgentTone::Tide,
        ),
        AcpFlavor::Grok => (
            "Grok Build",
            "xAI Grok Build autonomous coding CLI",
            AgentShapeName::Pill,
            AgentTone::Slate,
        ),
        AcpFlavor::Antigravity => (
            "Antigravity",
            "Google Antigravity agentic CLI",
            AgentShapeName::Burst16,
            AgentTone::Sky,
        ),
        AcpFlavor::Muse => (
            "Muse",
            "Muse coding agent CLI",
            AgentShapeName::Flower5,
            AgentTone::Bloom,
        ),
        AcpFlavor::Pi => (
            "Pi",
            "Pi coding agent CLI",
            AgentShapeName::Pentagon,
            AgentTone::Citrus,
        ),
        _ => (
            "External CLI",
            "External ACP CLI crew",
            AgentShapeName::Wave10,
            AgentTone::Slate,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_side_panels_are_mutually_exclusive_and_toggle_closed() {
        let mut console_open = false;
        let mut inspector_open = false;

        toggle_exclusive_panel(&mut console_open, &mut inspector_open);
        assert!(console_open);
        assert!(!inspector_open);

        toggle_exclusive_panel(&mut inspector_open, &mut console_open);
        assert!(!console_open);
        assert!(inspector_open);

        toggle_exclusive_panel(&mut inspector_open, &mut console_open);
        assert!(!console_open);
        assert!(!inspector_open);
    }

    #[test]
    fn pagination_window_advances_and_clamps_to_total() {
        assert_eq!(advance_page_window(2, 2, 5), 4);
        assert_eq!(advance_page_window(4, 2, 5), 5);
        assert_eq!(advance_page_window(5, 2, 5), 5);
        assert_eq!(advance_page_window(20, 20, 35), 35);
    }

    #[test]
    fn provider_and_subscription_presets_cover_major_vendors() {
        let anth = provider_preset_defaults(ProviderKind::Anthropic);
        assert_eq!(anth.secret_key, Some("ANTHROPIC_API_KEY"));
        let gem = provider_preset_defaults(ProviderKind::Gemini);
        assert_eq!(gem.secret_key, Some("GEMINI_API_KEY"));
        let ollama = provider_preset_defaults(ProviderKind::Ollama);
        assert!(ollama.secret_key.is_none());

        assert_eq!(subscription_crew_defaults(AcpFlavor::ClaudeCode).0, "Claude");
        assert_eq!(subscription_crew_defaults(AcpFlavor::Codex).0, "Codex");
        assert_eq!(subscription_crew_defaults(AcpFlavor::GeminiCli).0, "Gemini");
    }

    #[test]
    fn boot_seeds_starter_agents_channels_and_snapshots() {
        let state = DesktopAppState::boot_for_test();
        let overview = state.overview.as_ref().expect("overview snapshot");
        assert_eq!(overview.agents.len(), 3);
        assert_eq!(overview.channels.len(), 1);
        assert!(state.conversation.is_some());
        assert!(state.scout.is_some());
        assert!(state.workflows.is_some());
        assert!(state.plugins.is_some());
        assert!(state.memory.is_some());
        assert!(state.host_status.is_some());
        assert_eq!(state.selected_agent_id, "atlas");
        assert_eq!(state.selected_crew_id(), CrewId::Nomi);
    }

    #[test]
    fn auth_session_and_locale_persist_across_restarts() {
        let dir = tempfile::tempdir().expect("tempdir");

        // Sign in with Email OTP and switch locale to Indonesian.
        {
            let mut state = DesktopAppState::boot_for_test_at(dir.path());
            assert!(!state.auth.is_authenticated());
            assert_eq!(state.auth.locale, AuthLocale::En);

            let now = current_time_ms();
            let code = state
                .auth
                .request_code("budi@warungkopi.id", now)
                .expect("request code");
            assert!(state.auth.paste_otp_text(&code));
            state.auth.verify_code(now + 1000).expect("verify code");
            state.auth.toggle_locale();
            state.persist_auth_session();
            state.persist_auth_locale();
        }

        // Reboot against the same SQLite directory and verify restoration.
        {
            let mut state = DesktopAppState::boot_for_test_at(dir.path());
            assert!(state.auth.is_authenticated());
            assert_eq!(
                state.auth.session.as_ref().map(|s| s.email.as_str()),
                Some("budi@warungkopi.id")
            );
            assert_eq!(state.auth.locale, AuthLocale::Id);

            // Sign out and persist removal.
            state.auth.sign_out();
            state.persist_auth_session();
        }

        // Reboot again and confirm signed-out state with locale retained.
        {
            let state = DesktopAppState::boot_for_test_at(dir.path());
            assert!(!state.auth.is_authenticated());
            assert_eq!(state.auth.locale, AuthLocale::Id);
        }
    }

    #[test]
    fn drain_streams_ticks_auth_resend_countdown_on_verify_step() {
        let mut state = DesktopAppState::boot_for_test();
        let now = current_time_ms();
        state
            .auth
            .request_code("sari@warungkopi.id", now)
            .expect("request code");
        assert!(!state.auth.is_authenticated());
        assert_eq!(state.auth.step, AuthStep::VerifyCode);
        state.last_auth_countdown_sec = None;

        // First drain observes initial remaining seconds and flags dirty.
        assert!(state.drain_streams());
        let first_sec = state.last_auth_countdown_sec;
        assert!(first_sec.is_some());

        // Simulating a stale previous second triggers another repaint tick.
        state.last_auth_countdown_sec = first_sec.map(|s| s.saturating_add(5));
        assert!(state.drain_streams());
    }

    #[test]
    fn filtered_agents_and_channels_respect_search_and_unread_filter() {
        let mut state = DesktopAppState::boot_for_test();
        assert_eq!(state.filtered_agents().len(), 3);
        assert_eq!(state.filtered_channels().len(), 1);

        state.sidebar_search = "forge".into();
        let hits = state.filtered_agents();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].agent.id, "forge");
        assert!(state.filtered_channels().is_empty());

        state.sidebar_search = "launch".into();
        assert_eq!(state.filtered_channels().len(), 1);

        state.sidebar_search.clear();
        state.crew_filter = CrewFilter::Unread;
        assert!(state.filtered_agents().is_empty());
        assert_eq!(state.needs_you_count(), 0);
    }

    #[test]
    fn create_crew_member_creates_native_and_acp_agents_and_selects_them() {
        let mut state = DesktopAppState::boot_for_test();
        state.create_crew_member(
            "Koda",
            "",
            AgentRuntimeKind::Native,
            AcpFlavor::ClaudeCode,
            AgentShapeName::Cookie6,
            AgentTone::Tide,
        );
        let koda = state.selected_agent().expect("koda selected");
        assert_eq!(koda.agent.name, "Koda");
        assert_eq!(koda.agent.title, "Custom Specialist");
        assert_eq!(koda.agent.runtime_kind, AgentRuntimeKind::Native);
        assert_eq!(state.active_page, NavPage::Chats);
        assert_eq!(
            state.selected_agent_look(),
            (AgentShapeName::Cookie6, AgentTone::Tide)
        );
        assert!(state.toast_message.as_deref().unwrap().contains("Koda"));

        state.create_crew_member(
            "",
            "",
            AgentRuntimeKind::AcpCli,
            AcpFlavor::ClaudeCode,
            AgentShapeName::Clover4,
            AgentTone::Bloom,
        );
        let acp = state.selected_agent().expect("acp agent selected");
        assert_eq!(acp.agent.name, "Claude");
        assert_eq!(acp.agent.title, "Claude subscription via official CLI");
        assert_eq!(acp.agent.runtime_kind, AgentRuntimeKind::AcpCli);
        assert_eq!(acp.agent.acp_flavor, Some(AcpFlavor::ClaudeCode));
    }

    #[test]
    fn create_sample_workflow_saves_dag_and_sets_toast() {
        let mut state = DesktopAppState::boot_for_test();
        let before = state
            .workflows
            .as_ref()
            .map(|w| w.workflows.len())
            .unwrap_or(0);
        state.create_sample_workflow();
        let after = state
            .workflows
            .as_ref()
            .map(|w| w.workflows.len())
            .unwrap_or(0);
        assert_eq!(after, before + 1);
        assert!(state
            .toast_message
            .as_deref()
            .unwrap()
            .contains("Daily Digest"));
    }

    #[test]
    fn create_sample_http_tool_validates_inputs_and_registers_tool() {
        let mut state = DesktopAppState::boot_for_test();
        state.create_sample_http_tool("", "https://example.com");
        assert!(state.status_banner.is_some());

        let before = state
            .plugins
            .as_ref()
            .map(|p| p.custom_tools.len())
            .unwrap_or(0);
        state.create_sample_http_tool("fetch_ip", "https://api.example.com/ip?q={query}");
        let after = state
            .plugins
            .as_ref()
            .map(|p| p.custom_tools.len())
            .unwrap_or(0);
        assert_eq!(after, before + 1);
        assert_eq!(state.toast_message.as_deref(), Some("Added tool fetch_ip"));
    }

    #[test]
    fn create_mcp_grant_issues_bearer_token() {
        let mut state = DesktopAppState::boot_for_test();
        assert!(state.last_mcp_grant_token.is_none());
        state.create_mcp_grant("Test Client");
        assert!(state.last_mcp_grant_token.as_ref().is_some_and(|t| !t.is_empty()));
        assert_eq!(
            state.toast_message.as_deref(),
            Some("Created MCP bearer token")
        );
    }

    #[test]
    fn toggle_reasoning_and_active_conversation_id_switch_cleanly() {
        let mut state = DesktopAppState::boot_for_test();
        state.toggle_reasoning("msg-1:0".into());
        assert!(state.expanded_reasoning.contains("msg-1:0"));
        state.toggle_reasoning("msg-1:0".into());
        assert!(!state.expanded_reasoning.contains("msg-1:0"));

        state.active_page = NavPage::Chats;
        assert_eq!(state.active_conversation_id(), "atlas");
        state.active_page = NavPage::Channels;
        assert_eq!(state.active_conversation_id(), "launch-room");
    }

    #[test]
    fn send_chat_message_ignores_blank_and_transitions_home_to_chats() {
        let mut state = DesktopAppState::boot_for_test();
        assert_eq!(state.active_page, NavPage::ShowcaseSession);
        state.active_page = NavPage::Home;

        state.send_chat_message("   \n\t ".into());
        assert_eq!(state.active_page, NavPage::Home);

        state.send_chat_message("Hello Atlas".into());
        assert_eq!(state.active_page, NavPage::Chats);
        let conv = state.conversation.as_ref().expect("conversation snapshot");
        assert!(conv.messages.iter().any(|m| m.text == "Hello Atlas"));
    }

    #[test]
    fn permissions_onboarding_persists_across_restart_and_can_reopen() {
        let dir = std::env::temp_dir()
            .join(format!("nomibot-perms-persist-{}", uuid::Uuid::new_v4()));
        {
            let mut state = DesktopAppState::boot_for_test_at(&dir);
            assert!(!state.permissions.completed);
            state.complete_permissions_onboarding();
            assert!(state.permissions.completed);
        }
        {
            let mut reopened = DesktopAppState::boot_for_test_at(&dir);
            assert!(reopened.permissions.completed);
            reopened.reopen_permissions_screen();
            assert!(!reopened.permissions.completed);
            assert!(reopened.permissions_reopened_from_app);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_setup_onboarding_can_connect_or_skip_and_persists_across_restart() {
        let dir = std::env::temp_dir()
            .join(format!("nomibot-agent-setup-{}", uuid::Uuid::new_v4()));
        {
            let mut state = DesktopAppState::boot_for_test_at(&dir);
            assert!(!state.agent_setup_completed);
            state.skip_agent_setup();
            assert!(state.agent_setup_completed);
        }
        {
            let mut reopened = DesktopAppState::boot_for_test_at(&dir);
            assert!(reopened.agent_setup_completed);
            reopened.reopen_agent_setup_screen();
            assert!(!reopened.agent_setup_completed);
            assert!(reopened.agent_setup_reopened_from_app);

            reopened.complete_agent_setup_with_provider(AcpFlavor::Antigravity);
            assert!(reopened.agent_setup_completed);
            assert!(!reopened.agent_setup_reopened_from_app);
            assert_eq!(reopened.default_cli_flavor, Some(AcpFlavor::Antigravity));
            assert_eq!(reopened.active_page, NavPage::Chats);
            let agents = &reopened.overview.as_ref().expect("overview").agents;
            assert!(!agents.is_empty());
            for a in agents {
                assert_eq!(a.agent.runtime_kind, AgentRuntimeKind::AcpCli);
                assert_eq!(a.agent.acp_flavor, Some(AcpFlavor::Antigravity));
            }

            let first_id = agents[0].agent.id.clone();
            reopened.set_agent_provider(&first_id, Some(AcpFlavor::ClaudeCode));
            let updated_first = reopened
                .overview
                .as_ref()
                .unwrap()
                .agents
                .iter()
                .find(|a| a.agent.id == first_id)
                .unwrap();
            assert_eq!(updated_first.agent.acp_flavor, Some(AcpFlavor::ClaudeCode));
        }
        {
            let after_restart = DesktopAppState::boot_for_test_at(&dir);
            assert_eq!(
                after_restart.default_cli_flavor,
                Some(AcpFlavor::Antigravity)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn antigravity_auth_code_saves_persists_and_clears_cleanly() {
        let dir = std::env::temp_dir()
            .join(format!("nomibot-agy-code-{}", uuid::Uuid::new_v4()));
        {
            let mut state = DesktopAppState::boot_for_test_at(&dir);
            assert!(!state.save_antigravity_auth_code("   "));
            assert!(state.save_antigravity_auth_code("agy-code-demo-123456"));
            assert!(state.antigravity_auth_code_saved);
            assert!(state
                .cli_subscriptions
                .iter()
                .find(|s| s.spec.flavor == AcpFlavor::Antigravity)
                .is_some_and(|s| s.authenticated));
        }
        {
            let mut reopened = DesktopAppState::boot_for_test_at(&dir);
            assert!(reopened.antigravity_auth_code_saved);
            reopened.clear_antigravity_auth_code();
            assert!(!reopened.antigravity_auth_code_saved);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_picker_updates_selected_or_all_crew_and_tracks_fetch_state() {
        let mut state = DesktopAppState::boot_for_test();
        state.open_model_picker();
        assert!(state.model_picker_open);
        state.model_picker_cache.insert(
            ModelPickerProvider::Cli(AcpFlavor::Antigravity),
            ModelFetchState::Loaded(vec![DiscoveredModel {
                id: "gemini-4-neon-high".into(),
                label: "Gemini Neon (High)".into(),
            }]),
        );

        state.apply_model_picker_selection(
            ModelPickerProvider::Cli(AcpFlavor::Antigravity),
            "gemini-4-neon-high",
            false,
        );
        assert!(!state.model_picker_open);
        let selected = state.selected_agent().expect("selected agent");
        assert_eq!(selected.agent.runtime_kind, AgentRuntimeKind::AcpCli);
        assert_eq!(selected.agent.acp_flavor, Some(AcpFlavor::Antigravity));
        assert_eq!(selected.agent.model_id, "gemini-4-neon-high");

        state.apply_model_picker_selection(
            ModelPickerProvider::Cli(AcpFlavor::ClaudeCode),
            "claude-opus-5-5-high",
            true,
        );
        let agents = &state.overview.as_ref().expect("overview").agents;
        for a in agents {
            assert_eq!(a.agent.runtime_kind, AgentRuntimeKind::AcpCli);
            assert_eq!(a.agent.acp_flavor, Some(AcpFlavor::ClaudeCode));
            assert_eq!(a.agent.model_id, "claude-opus-5-5-high");
        }
    }

    #[test]
    fn project_folder_is_set_named_and_reset_for_the_selected_crew_member() {
        let mut state = DesktopAppState::boot_for_test();
        let own_folder = state.selected_agent().unwrap().agent.workspace_dir.clone();
        assert_eq!(state.project_folder_name(), None);

        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("warung-kopi");
        std::fs::create_dir(&project).unwrap();
        state.set_project_folder("atlas", &project);
        assert_eq!(state.selected_agent().unwrap().agent.workspace_dir, project.to_string_lossy());
        assert_eq!(state.project_folder_name().as_deref(), Some("warung-kopi"));
        assert_eq!(state.toast_message.as_deref(), Some("Atlas now works in warung-kopi"));

        state.clear_project_folder("atlas");
        assert_eq!(state.selected_agent().unwrap().agent.workspace_dir, own_folder);
        assert_eq!(state.project_folder_name(), None);
    }

    #[test]
    fn missing_project_folder_keeps_the_old_one_and_shows_why() {
        let mut state = DesktopAppState::boot_for_test();
        let before = state.selected_agent().unwrap().agent.workspace_dir.clone();
        state.toast_message = None;
        state.set_project_folder("atlas", std::path::Path::new("/no/such/folder"));
        assert_eq!(state.selected_agent().unwrap().agent.workspace_dir, before);
        assert_eq!(state.toast_message, None);
        assert_eq!(
            state.status_banner.as_deref(),
            Some("Choose a folder that exists on this computer.")
        );
    }

    #[test]
    fn permission_level_changes_for_one_crew_member() {
        let mut state = DesktopAppState::boot_for_test();
        state.set_agent_permission("atlas", PermissionLevel::Ask);
        let level = |id: &str| {
            let agents = &state.overview.as_ref().unwrap().agents;
            agents.iter().find(|a| a.agent.id == id).unwrap().agent.permission_level
        };
        assert_eq!(level("atlas"), PermissionLevel::Ask);
        assert_eq!(level("forge"), PermissionLevel::Confined);
    }

    #[test]
    fn permission_hint_says_what_the_selected_runtime_will_do() {
        use AgentRuntimeKind::{AcpCli, Native};
        let hint = |kind, flavor, level| permission_hint(kind, flavor, level);
        let claude = Some(AcpFlavor::ClaudeCode);
        assert!(hint(AcpCli, claude, PermissionLevel::Ask).contains("without changing"));
        assert!(hint(Native, None, PermissionLevel::Ask).starts_with("Asks before"));
        assert!(hint(AcpCli, claude, PermissionLevel::FullAccess).contains("without asking"));
        for level in [PermissionLevel::Ask, PermissionLevel::Confined, PermissionLevel::FullAccess] {
            assert!(hint(AcpCli, Some(AcpFlavor::GeminiCli), level).contains("its own permission settings"));
        }
    }

    #[test]
    fn studio_projects_filter_create_and_open_session() {
        let mut state = DesktopAppState::boot_for_test();
        assert!(!state.studio_projects.is_empty());

        state.studio_filter = StudioFilter::Video;
        assert!(state
            .filtered_studio_projects()
            .iter()
            .all(|p| p.kind == StudioProjectKind::Video));

        let before = state.studio_projects.len();
        state.create_studio_project(StudioProjectKind::Code, "Checkout API");
        assert_eq!(state.studio_projects.len(), before + 1);
        assert_eq!(state.active_page, NavPage::Chats);
        assert!(state.selected_studio_project_id.is_some());

        state.open_workspace_hub(WorkspaceHubTab::Plugins);
        assert_eq!(state.active_page, NavPage::WorkspaceHub);
        assert_eq!(state.workspace_hub_tab, WorkspaceHubTab::Plugins);
    }
}
