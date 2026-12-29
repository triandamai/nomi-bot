use crate::compaction::ContextBudgetState;
use crate::event::DomainEventEnvelope;
use crate::model::{
    AgentPhase, AgentProfile, Artifact, ArtifactApproval, ArtifactVersion, ChannelView, ContextProviderView, Department, DepartmentParticipant, ExecutionAttempt, ExecutionAttemptStatus, FollowUpItem, IncomingMcpGrant, McpServerConfig, MemoryBackendConfig, MemoryItem, MessageView, Organization, PairedDeviceView, Project, ProjectContext, ProjectParticipant, ProviderConfig, QueueItemView, RoutineSpec, ScoutConfig, SkillView, Task, TaskDependency, ThreadSummary,
};
use crate::plugin_manifest::CustomToolManifest;
use crate::workflow_graph::WorkflowGraph;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SnapshotQuery {
    OrganizationList,
    DepartmentList {
        organization_id: String,
    },
    DepartmentDetail {
        department_id: String,
    },
    ProjectList {
        organization_id: String,
    },
    ProjectDetail {
        project_id: String,
    },
    ProjectTasks {
        project_id: String,
    },
    ProjectArtifacts {
        project_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ArtifactDetail {
        artifact_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ArtifactVersion {
        artifact_id: String,
        version: u64,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ArtifactPreview {
        artifact_id: String,
        version: u64,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ArtifactExports {
        artifact_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ArtifactApprovals {
        artifact_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    TaskDetail {
        task_id: String,
    },
    TaskExecutionHistory {
        task_id: String,
    },
    ExecutionAttemptDetail {
        attempt_id: String,
        limit: Option<u32>,
    },
    OrganizationOverview {
        organization_id: String,
    },
    PlanDetail {
        task_id: String,
    },
    StudioStatus,
    /// The files in a project's folder.
    ProjectFiles {
        project_id: String,
    },
    ProjectFile {
        project_id: String,
        path: String,
    },
    CrewCatalog {
        search: Option<String>,
    },
    /// Checks and describes a package file without saving it.
    CrewPackageFile {
        package: String,
    },
    CrewPackageDetail {
        digest: String,
    },
    ProjectAutomations {
        project_id: String,
    },
    WorkspaceOverview,
    AgentList,
    Conversation {
        conversation_id: String,
        thread_id: Option<String>,
        limit: Option<u32>,
    },
    ChannelList,
    ScoutDashboard,
    WorkflowList,
    PluginsStudio,
    MemoryExplorer {
        query: Option<String>,
        scope_id: Option<String>,
    },
    HostStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotResponse {
    pub as_of_seq: u64,
    pub captured_at_ms: u64,
    pub data: SnapshotData,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SnapshotData {
    OrganizationList(OrganizationListSnapshot),
    DepartmentList(DepartmentListSnapshot),
    DepartmentDetail(DepartmentDetailSnapshot),
    ProjectList(ProjectListSnapshot),
    ProjectDetail(ProjectDetailSnapshot),
    ProjectTasks(TaskListSnapshot),
    ProjectArtifacts(ArtifactListSnapshot),
    ArtifactDetail(ArtifactDetailSnapshot),
    ArtifactVersion(ArtifactVersionSnapshot),
    ArtifactApprovals(ArtifactApprovalListSnapshot),
    ArtifactPreview(crate::deliverable::ArtifactPreview),
    ArtifactExports(ArtifactExportListSnapshot),
    TaskDetail(TaskDetailSnapshot),
    TaskExecutionHistory(TaskExecutionHistorySnapshot),
    ExecutionAttemptDetail(ExecutionAttemptDetailSnapshot),
    OrganizationOverview(crate::overview::OrganizationOverview),
    PlanDetail(crate::overview::PlanDetail),
    StudioStatus(crate::plan::StudioStatusSnapshot),
    ProjectFiles(ProjectFilesSnapshot),
    ProjectFile(ProjectFileSnapshot),
    CrewCatalog(crate::crew_package::CrewCatalogSnapshot),
    CrewPackagePreview(crate::crew_package::CrewPackagePreview),
    ProjectAutomations(crate::automation::ProjectAutomationsSnapshot),
    WorkspaceOverview(WorkspaceOverviewSnapshot),
    AgentList(AgentListSnapshot),
    Conversation(ConversationSnapshot),
    ChannelList(ChannelListSnapshot),
    ScoutDashboard(ScoutDashboardSnapshot),
    WorkflowList(WorkflowListSnapshot),
    PluginsStudio(PluginsStudioSnapshot),
    MemoryExplorer(MemoryExplorerSnapshot),
    HostStatus(HostStatusSnapshot),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganizationListSnapshot {
    pub organizations: Vec<Organization>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartmentListSnapshot {
    pub departments: Vec<Department>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartmentDetailSnapshot {
    pub department: Department,
    pub participants: Vec<DepartmentParticipant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectListSnapshot {
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDetailSnapshot {
    pub project: Project,
    pub context: ProjectContext,
    pub participants: Vec<ProjectParticipant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactListSnapshot {
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDetailSnapshot {
    pub artifact: Artifact,
    pub approvals: Vec<ArtifactApproval>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVersionSnapshot {
    pub version: ArtifactVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactApprovalListSnapshot {
    pub approvals: Vec<ArtifactApproval>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactExportListSnapshot {
    pub exports: Vec<crate::deliverable::ArtifactExport>,
}

pub const MAX_PROJECT_FILES: usize = 2_000;
pub const MAX_PROJECT_FILE_CHARS: usize = 200_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFilesSnapshot {
    /// Paths inside the project folder, folders first.
    pub files: Vec<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFileSnapshot {
    pub path: String,
    /// Missing when the file is not text.
    pub text: Option<String>,
    pub truncated: bool,
}

impl SnapshotQuery {
    /// Whether this reads files on the computer that runs Nomi.
    pub fn reads_host_files(&self) -> bool {
        matches!(self, Self::ProjectFiles { .. } | Self::ProjectFile { .. })
    }

    /// The participant this query claims to act as, for queries that take one.
    pub fn acting_participant(&self) -> Option<(&str, crate::model::ParticipantKind)> {
        match self {
            Self::ProjectArtifacts {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ArtifactDetail {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ArtifactVersion {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ArtifactPreview {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ArtifactExports {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ArtifactApprovals {
                participant_id,
                participant_kind,
                ..
            } => Some((participant_id, *participant_kind)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListSnapshot {
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDetailSnapshot {
    pub task: Task,
    pub dependencies: Vec<TaskDependency>,
    pub dependents: Vec<TaskDependency>,
    pub children: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionAttemptView {
    pub id: String,
    pub task_id: String,
    pub attempt_number: u32,
    pub status: ExecutionAttemptStatus,
    pub lease_owner: Option<String>,
    pub lease_generation: u64,
    pub lease_expires_at_ms: Option<u64>,
    pub available_at_ms: u64,
    pub approval_request_id: Option<String>,
    pub checkpoint_revision: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

impl From<ExecutionAttempt> for ExecutionAttemptView {
    fn from(attempt: ExecutionAttempt) -> Self {
        Self {
            id: attempt.id,
            task_id: attempt.task_id,
            attempt_number: attempt.attempt_number,
            status: attempt.status,
            lease_owner: attempt.lease_owner,
            lease_generation: attempt.lease_generation,
            lease_expires_at_ms: attempt.lease_expires_at_ms,
            available_at_ms: attempt.available_at_ms,
            approval_request_id: attempt.approval_request_id,
            checkpoint_revision: attempt.checkpoint_revision,
            created_at_ms: attempt.created_at_ms,
            updated_at_ms: attempt.updated_at_ms,
            finished_at_ms: attempt.finished_at_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskExecutionHistorySnapshot {
    pub task_id: String,
    pub attempts: Vec<ExecutionAttemptView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionAttemptDetailSnapshot {
    pub attempt: ExecutionAttemptView,
    pub events: Vec<DomainEventEnvelope>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStatusSummary {
    pub agent: AgentProfile,
    pub phase: AgentPhase,
    pub queued_count: u32,
    pub pending_approvals: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceOverviewSnapshot {
    pub host_name: String,
    pub agents: Vec<AgentStatusSummary>,
    pub channels: Vec<ChannelView>,
    pub scout_today_count: u32,
    pub pending_approvals_total: u32,
    pub paired_devices_count: u32,
    pub providers_configured: u32,
    pub mcp_servers_count: u32,
    pub skills_count: u32,
    pub custom_tools_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentListSnapshot {
    pub agents: Vec<AgentStatusSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationSnapshot {
    pub conversation_id: String,
    pub thread_id: String,
    pub threads: Vec<ThreadSummary>,
    pub messages: Vec<MessageView>,
    pub queue: Vec<QueueItemView>,
    pub streaming_draft: Option<String>,
    pub streaming_thinking: Option<String>,
    pub context_budget: Option<ContextBudgetState>,
    pub phase: AgentPhase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelListSnapshot {
    pub channels: Vec<ChannelView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRunView {
    pub id: String,
    pub routine_id: String,
    pub status: String,
    pub check_triggered: bool,
    pub summary: String,
    pub started_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoutDashboardSnapshot {
    pub config: ScoutConfig,
    pub today: Vec<FollowUpItem>,
    pub all_open: Vec<FollowUpItem>,
    pub history: Vec<FollowUpItem>,
    pub routines: Vec<RoutineSpec>,
    pub recent_runs: Vec<RoutineRunView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowRunView {
    pub id: String,
    pub workflow_id: String,
    pub status: String,
    pub current_node: Option<String>,
    pub output: Option<Value>,
    pub started_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowListSnapshot {
    pub workflows: Vec<WorkflowGraph>,
    pub recent_runs: Vec<WorkflowRunView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledPluginView {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub tool_count: u32,
    pub mcp_count: u32,
    pub skill_count: u32,
    pub installed_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginsStudioSnapshot {
    pub providers: Vec<ProviderConfig>,
    pub custom_tools: Vec<CustomToolManifest>,
    pub mcp_servers: Vec<McpServerConfig>,
    pub mcp_grants: Vec<IncomingMcpGrant>,
    pub skills: Vec<SkillView>,
    pub context_providers: Vec<ContextProviderView>,
    pub installed_plugins: Vec<InstalledPluginView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryExplorerSnapshot {
    pub backend: MemoryBackendConfig,
    pub items: Vec<MemoryItem>,
    pub total_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostStatusSnapshot {
    pub host_id: String,
    pub host_name: String,
    pub listen_addr: String,
    pub active_pairing_code: Option<String>,
    pub pairing_expires_at_ms: Option<u64>,
    pub paired_devices: Vec<PairedDeviceView>,
    pub uptime_secs: u64,
    pub version: String,
}
