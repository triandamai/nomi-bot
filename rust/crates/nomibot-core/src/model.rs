use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionLevel {
    FullAccess,
    #[default]
    Confined,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentRuntimeKind {
    #[default]
    Native,
    AcpCli,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentPhase {
    #[default]
    Idle,
    Thinking,
    CallingTool,
    WritingReply,
    WaitingApproval,
    WaitingAnswer,
    Retrying,
    Compacting,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AcpFlavor {
    #[default]
    Generic,
    ClaudeCode,
    Codex,
    GeminiCli,
    OpenCode,
    Cursor,
    Cline,
    Grok,
    Antigravity,
    Muse,
    Pi,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub name: String,
    pub title: String,
    pub avatar_seed: String,
    pub accent_color: String,
    pub system_soul: String,
    pub base_soul_id: Option<String>,
    pub workspace_dir: String,
    pub runtime_kind: AgentRuntimeKind,
    pub acp_flavor: Option<AcpFlavor>,
    pub acp_command: Option<String>,
    /// Compatibility field: this currently identifies a provider account.
    pub provider_id: String,
    pub model_id: String,
    pub permission_level: PermissionLevel,
    pub pinned: bool,
    pub hidden: bool,
    pub uses_memory: bool,
    pub max_tool_turns: u32,
    pub enabled_tools: Vec<String>,
    pub enabled_mcp_servers: Vec<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDraft {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub avatar_seed: String,
    #[serde(default)]
    pub accent_color: String,
    #[serde(default)]
    pub system_soul: String,
    pub base_soul_id: Option<String>,
    pub workspace_dir: Option<String>,
    #[serde(default)]
    pub runtime_kind: AgentRuntimeKind,
    pub acp_flavor: Option<AcpFlavor>,
    pub acp_command: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    #[serde(default)]
    pub permission_level: PermissionLevel,
    #[serde(default = "default_true")]
    pub uses_memory: bool,
    #[serde(default)]
    pub enabled_tools: Vec<String>,
    #[serde(default)]
    pub enabled_mcp_servers: Vec<String>,
}

fn default_true() -> bool {
    true
}

/// What a new crew member is built on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrewBase {
    /// Scout picks the specialist that fits the description.
    #[default]
    Scout,
    /// A general helper, exactly as asked.
    General,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentModel {
    pub runtime_kind: AgentRuntimeKind,
    pub acp_flavor: Option<AcpFlavor>,
    pub provider_id: Option<String>,
    pub model_id: String,
}

/// A crew member described in a person's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMemberDraft {
    pub name: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub base: CrewBase,
    #[serde(default)]
    pub avatar_seed: String,
    #[serde(default)]
    pub accent_color: String,
    /// The main crew member's model when absent.
    pub model: Option<AgentModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPatch {
    pub name: Option<String>,
    pub title: Option<String>,
    pub accent_color: Option<String>,
    pub system_soul: Option<String>,
    pub runtime_kind: Option<AgentRuntimeKind>,
    pub acp_flavor: Option<AcpFlavor>,
    pub acp_command: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub permission_level: Option<PermissionLevel>,
    pub pinned: Option<bool>,
    pub hidden: Option<bool>,
    pub uses_memory: Option<bool>,
    pub max_tool_turns: Option<u32>,
    pub enabled_tools: Option<Vec<String>>,
    pub enabled_mcp_servers: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub id: String,
    pub agent_id: String,
    pub title: String,
    pub is_main: bool,
    pub parent_thread_id: Option<String>,
    pub branched_from_message_id: Option<String>,
    pub message_count: u32,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConversationTarget {
    Agent {
        agent_id: String,
        thread_id: Option<String>,
    },
    Channel {
        channel_id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueAction {
    Pause,
    Resume,
    CancelItem,
    ClearAll,
    MoveUp,
    MoveDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueItemStatus {
    Queued,
    Paused,
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItemView {
    pub id: String,
    pub agent_id: String,
    pub thread_id: String,
    pub preview: String,
    pub sender: String,
    pub status: QueueItemStatus,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum StopScope {
    ThisChat { conversation_id: String },
    Agent { agent_id: String },
    Everything,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Accept,
    Decline,
    AlwaysAllowForAgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub path: Option<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextRef {
    pub provider_id: String,
    pub uri: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelView {
    pub id: String,
    pub name: String,
    pub topic: String,
    pub owner_agent_id: Option<String>,
    pub member_agent_ids: Vec<String>,
    pub archived: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpTopic {
    #[default]
    Deadlines,
    Replies,
    NextSteps,
    Ideas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpStatus {
    #[default]
    Open,
    Snoozed,
    Completed,
    Dismissed,
    Parked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpItem {
    pub id: String,
    pub agent_id: String,
    pub thread_id: Option<String>,
    pub source_message_id: Option<String>,
    pub topic: FollowUpTopic,
    pub title: String,
    pub detail: String,
    pub draft_reply: Option<String>,
    pub status: FollowUpStatus,
    pub pinned: bool,
    pub due_at_ms: Option<u64>,
    pub snoozed_until_ms: Option<u64>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpAction {
    Complete,
    Dismiss,
    Pin,
    Unpin,
    Snooze { until_ms: u64 },
    Reopen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoutConfig {
    pub enabled: bool,
    pub topic_deadlines: bool,
    pub topic_replies: bool,
    pub topic_next_steps: bool,
    pub topic_ideas: bool,
    pub alert_window_start_hour: u8,
    pub alert_window_end_hour: u8,
    pub daily_review_cap: u32,
    pub skill_learning_enabled: bool,
    pub notify_enabled: bool,
    pub reviews_today: u32,
}

impl Default for ScoutConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            topic_deadlines: true,
            topic_replies: true,
            topic_next_steps: true,
            topic_ideas: false,
            alert_window_start_hour: 9,
            alert_window_end_hour: 19,
            daily_review_cap: 12,
            skill_learning_enabled: true,
            notify_enabled: true,
            reviews_today: 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoutConfigPatch {
    pub enabled: Option<bool>,
    pub topic_deadlines: Option<bool>,
    pub topic_replies: Option<bool>,
    pub topic_next_steps: Option<bool>,
    pub topic_ideas: Option<bool>,
    pub alert_window_start_hour: Option<u8>,
    pub alert_window_end_hour: Option<u8>,
    pub daily_review_cap: Option<u32>,
    pub skill_learning_enabled: Option<bool>,
    pub notify_enabled: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoutineTriggerKind {
    #[default]
    Interval,
    Cron,
    Webhook,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineSpec {
    pub id: String,
    pub agent_id: String,
    pub name: String,
    pub prompt: String,
    pub trigger_kind: RoutineTriggerKind,
    pub schedule: String,
    pub check_script: Option<String>,
    pub quiet_run: bool,
    pub enabled: bool,
    pub flow_targets: Vec<String>,
    pub last_run_at_ms: Option<u64>,
    pub last_status: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    OpenAiCompatible,
    Anthropic,
    Gemini,
    Ollama,
    DeepSeek,
    OpenRouter,
    Fake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderAuthMethod {
    #[default]
    None,
    CredentialReference,
}

/// A user's connection to a provider family. `credential_ref` names a value
/// held by a host secret store or environment; it is never the credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAccount {
    pub id: String,
    pub provider_id: ProviderKind,
    pub label: String,
    pub base_url: String,
    pub default_model_id: String,
    pub auth_method: ProviderAuthMethod,
    #[serde(default, skip_serializing)]
    pub credential_ref: Option<String>,
    pub enabled: bool,
}

/// Provider-scoped model metadata. Model discovery and capability negotiation
/// are intentionally separate from account authentication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub provider_id: ProviderKind,
    pub display_name: String,
    pub context_window: Option<u32>,
}

/// Compatibility DTO retained while existing commands and clients migrate to
/// the provider-account vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub default_model: String,
    pub api_key_secret: Option<String>,
    pub api_key_inline: Option<String>,
    pub enabled: bool,
}

impl From<ProviderAccount> for ProviderConfig {
    fn from(account: ProviderAccount) -> Self {
        Self {
            id: account.id,
            label: account.label,
            kind: account.provider_id,
            base_url: account.base_url,
            default_model: account.default_model_id,
            api_key_secret: account.credential_ref,
            api_key_inline: None,
            enabled: account.enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    #[default]
    Http,
    Stdio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: McpTransport,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env_keys: Vec<String>,
    pub headers: HashMap<String, String>,
    pub bearer_secret_key: Option<String>,
    pub enabled: bool,
    pub discovered_tools: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum McpGrantPreset {
    #[default]
    ReadOnly,
    RequestWork,
    ManageSelected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingMcpGrant {
    pub id: String,
    pub client_name: String,
    pub token_hash: Option<String>,
    pub preset: McpGrantPreset,
    pub allowed_agent_ids: Vec<String>,
    pub allowed_workflow_ids: Vec<String>,
    pub daily_call_limit: u32,
    pub calls_used_today: u32,
    pub revoked: bool,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    Preference,
    Person,
    Routine,
    Goal,
    #[default]
    Fact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryScopeKind {
    #[default]
    GlobalUser,
    Agent,
    Channel,
    Project,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: String,
    pub content: String,
    pub kind: MemoryKind,
    pub scope: MemoryScopeKind,
    pub scope_id: Option<String>,
    pub weight: f64,
    pub pinned: bool,
    pub archived: bool,
    pub created_at_ms: u64,
    pub last_used_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryDraft {
    pub id: Option<String>,
    pub content: String,
    #[serde(default)]
    pub kind: MemoryKind,
    #[serde(default)]
    pub scope: MemoryScopeKind,
    pub scope_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryBackendKind {
    #[default]
    LocalSqlite,
    MarkdownVault,
    McpAdapter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryBackendConfig {
    pub kind: MemoryBackendKind,
    pub token_budget: u32,
    pub min_similarity: f64,
    pub vault_path: Option<String>,
    pub mcp_server_id: Option<String>,
}

impl Default for MemoryBackendConfig {
    fn default() -> Self {
        Self {
            kind: MemoryBackendKind::LocalSqlite,
            token_budget: 800,
            min_similarity: 0.2,
            vault_path: None,
            mcp_server_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextProviderView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub priority: u32,
    pub token_budget: u32,
    pub config: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillView {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub source_root: String,
    pub enabled: bool,
    pub version: Option<String>,
    pub agent_id: Option<String>,
    pub references_count: u32,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDeviceView {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub paired_at_ms: u64,
    pub last_seen_at_ms: u64,
    pub revoked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    User,
    #[default]
    Assistant,
    System,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageView {
    pub id: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub role: MessageRole,
    pub sender_name: String,
    pub sender_agent_id: Option<String>,
    pub text: String,
    pub blocks: Vec<crate::content_blocks::ContentBlock>,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizationRole {
    Owner,
    Admin,
    Member,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Organization {
    pub id: String,
    pub name: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganizationMember {
    pub organization_id: String,
    pub member_id: String,
    pub role: OrganizationRole,
    pub joined_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Department {
    pub id: String,
    pub organization_id: String,
    pub name: String,
    pub description: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Active,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub organization_id: String,
    pub department_id: Option<String>,
    pub name: String,
    pub description: String,
    pub status: ProjectStatus,
    pub context_revision: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub kind: Option<ProjectKind>,
    /// Where the whole crew works. Without one, each agent uses its own folder.
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    Game,
    App,
    Website,
    Software,
    Presentation,
    Video,
    Design,
    Document,
}

impl ProjectKind {
    pub const ALL: [Self; 8] = [
        Self::Game,
        Self::App,
        Self::Website,
        Self::Software,
        Self::Presentation,
        Self::Video,
        Self::Design,
        Self::Document,
    ];

    /// Used in sentences and in storage.
    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::App => "app",
            Self::Website => "website",
            Self::Software => "software",
            Self::Presentation => "presentation",
            Self::Video => "video",
            Self::Design => "design",
            Self::Document => "document",
        }
    }

    pub fn is_code(self) -> bool {
        matches!(
            self,
            Self::Game | Self::App | Self::Website | Self::Software
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProjectFolder {
    /// Makes a folder named after the project. Without a parent, Nomi keeps it with its data.
    New { parent: Option<String> },
    /// Uses a folder that is already on this computer.
    Existing { path: String },
    /// Copies a Git repository into a folder made for it.
    Repository { url: String, parent: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDraft {
    pub organization_id: String,
    pub department_id: Option<String>,
    pub name: String,
    pub description: String,
    pub kind: Option<ProjectKind>,
    pub folder: ProjectFolder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectContext {
    pub project_id: String,
    pub revision: u64,
    pub content: String,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticipantKind {
    OrganizationMember,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartmentParticipant {
    pub department_id: String,
    pub participant_id: String,
    pub participant_kind: ParticipantKind,
    pub role: String,
    pub joined_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectParticipant {
    pub project_id: String,
    pub participant_id: String,
    pub participant_kind: ParticipantKind,
    pub role: String,
    pub joined_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum CapabilityId {
    #[serde(rename = "code.execute")]
    CodeExecute,
    #[serde(rename = "code.repository")]
    CodeRepository,
    #[serde(rename = "research.web")]
    ResearchWeb,
    #[serde(rename = "document.create")]
    DocumentCreate,
    #[serde(rename = "presentation.create")]
    PresentationCreate,
    #[serde(rename = "image.generate")]
    ImageGenerate,
    #[serde(rename = "video.generate")]
    VideoGenerate,
    #[serde(rename = "audio.generate")]
    AudioGenerate,
    #[serde(rename = "media.edit")]
    MediaEdit,
    #[serde(rename = "browser.automate")]
    BrowserAutomate,
}

impl CapabilityId {
    pub const ALL: [Self; 10] = [
        Self::CodeExecute,
        Self::CodeRepository,
        Self::ResearchWeb,
        Self::DocumentCreate,
        Self::PresentationCreate,
        Self::ImageGenerate,
        Self::VideoGenerate,
        Self::AudioGenerate,
        Self::MediaEdit,
        Self::BrowserAutomate,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CodeExecute => "code.execute",
            Self::CodeRepository => "code.repository",
            Self::ResearchWeb => "research.web",
            Self::DocumentCreate => "document.create",
            Self::PresentationCreate => "presentation.create",
            Self::ImageGenerate => "image.generate",
            Self::VideoGenerate => "video.generate",
            Self::AudioGenerate => "audio.generate",
            Self::MediaEdit => "media.edit",
            Self::BrowserAutomate => "browser.automate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Code,
    Document,
    Presentation,
    Image,
    Video,
    Audio,
    SocialContent,
    Campaign,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub project_id: String,
    pub owner_id: String,
    pub owner_kind: ParticipantKind,
    pub title: String,
    pub kind: ArtifactKind,
    pub current_version: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactInput {
    pub artifact_id: String,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactProvenance {
    pub execution_id: Option<String>,
    pub agent_id: Option<String>,
    pub capability: CapabilityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVersion {
    pub artifact_id: String,
    pub version: u64,
    pub storage_key: String,
    pub media_type: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub provenance: ArtifactProvenance,
    pub input_artifacts: Vec<ArtifactInput>,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactApprovalStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactApprovalDecision {
    Approve,
    Reject,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactApproval {
    pub id: String,
    pub artifact_id: String,
    pub version: u64,
    pub requester_id: String,
    pub requester_kind: ParticipantKind,
    pub requested_at_ms: u64,
    pub status: ArtifactApprovalStatus,
    pub reviewer_id: Option<String>,
    pub decision_note: Option<String>,
    pub resolved_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Normal,
    High,
    Urgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAssignee {
    pub participant_id: String,
    pub participant_kind: ParticipantKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub assignee: Option<TaskAssignee>,
    pub created_by: String,
    pub correlation_id: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDependency {
    pub task_id: String,
    pub depends_on_task_id: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionAttemptStatus {
    Queued,
    Running,
    AwaitingApproval,
    AwaitingChildren,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionAttempt {
    pub id: String,
    pub task_id: String,
    pub attempt_number: u32,
    pub status: ExecutionAttemptStatus,
    pub lease_owner: Option<String>,
    pub lease_generation: u64,
    pub lease_expires_at_ms: Option<u64>,
    pub available_at_ms: u64,
    pub approval_request_id: Option<String>,
    pub checkpoint: Option<Value>,
    pub checkpoint_revision: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

impl ProjectDraft {
    /// The folder a person named on the computer that runs Nomi.
    pub fn host_folder(&self) -> Option<&str> {
        self.folder.host_path()
    }
}

impl ProjectFolder {
    /// The place on this computer it names, if any.
    pub fn host_path(&self) -> Option<&str> {
        match self {
            Self::New { parent } | Self::Repository { parent, .. } => parent.as_deref(),
            Self::Existing { path } => Some(path),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), crate::error::CoreError> {
        match self.host_path() {
            Some(path) if !std::path::Path::new(path).is_absolute() => Err(crate::error::CoreError::validation(
                Some("folder"),
                "Choose the full path of a folder.",
            )),
            _ => Ok(()),
        }
    }
}

/// Accepts `https://host/path`, `ssh://user@host/path`, and `user@host:path`. Anything else can
/// read local files, run commands, or leave a password in the copied repository.
pub(crate) fn is_repository_address(url: &str) -> bool {
    let word = |text: &str, extra: &str| {
        !text.is_empty()
            && !text.starts_with('-')
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    let path = |text: &str| {
        !text.starts_with('-')
            && text.chars().any(|c| c.is_ascii_alphanumeric())
            && text
                .chars()
                .all(|c| !c.is_whitespace() && !c.is_control() && !"?#@\\".contains(c))
    };
    let host = |text: &str| match text.split_once(':') {
        Some((name, port)) => word(name, ".-") && port.parse::<u16>().is_ok(),
        None => word(text, ".-"),
    };
    let user_and = |text: &str, host_ok: &dyn Fn(&str) -> bool| match text.split_once('@') {
        Some((user, rest)) => word(user, "._-") && host_ok(rest),
        None => host_ok(text),
    };
    if url.len() > 500 {
        return false;
    }
    if let Some(rest) = url.strip_prefix("https://") {
        rest.split_once('/').is_some_and(|(h, p)| host(h) && path(p))
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        rest.split_once('/')
            .is_some_and(|(h, p)| user_and(h, &host) && path(p))
    } else {
        url.split_once(':').is_some_and(|(h, p)| {
            h.contains('@') && user_and(h, &|name| word(name, ".-")) && path(p)
        })
    }
}
