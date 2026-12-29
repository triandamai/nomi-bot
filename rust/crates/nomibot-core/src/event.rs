use crate::automation::AutomationRunStatus;
use crate::content_blocks::SubagentStep;
use crate::model::{
    AgentPhase, ArtifactApprovalDecision, ArtifactInput, ArtifactKind, ArtifactProvenance,
    ExecutionAttemptStatus, ParticipantKind, TaskAssignee, TaskStatus,
};
use serde::{Deserialize, Serialize};

pub const LEGACY_EVENT_SCHEMA_VERSION: u16 = 1;
pub const CURRENT_EVENT_SCHEMA_VERSION: u16 = 7;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainEventEnvelope {
    #[serde(default = "default_event_schema_version")]
    pub schema_version: u16,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(default)]
    pub correlation_id: Option<String>,
    #[serde(default)]
    pub causation_id: Option<String>,
    pub seq: u64,
    pub timestamp_ms: u64,
    pub event: DomainEvent,
}

fn default_event_schema_version() -> u16 {
    LEGACY_EVENT_SCHEMA_VERSION
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DomainEvent {
    AgentCreated {
        agent_id: String,
        name: String,
    },
    AgentUpdated {
        agent_id: String,
    },
    AgentDeleted {
        agent_id: String,
    },
    OrganizationCreated {
        organization_id: String,
        name: String,
    },
    OrganizationDeleted {
        organization_id: String,
    },
    DepartmentCreated {
        department_id: String,
        organization_id: String,
        name: String,
    },
    DepartmentAgentAdded {
        department_id: String,
        agent_id: String,
    },
    DepartmentMemberAdded {
        department_id: String,
        member_id: String,
    },
    ProjectCreated {
        project_id: String,
        organization_id: String,
        name: String,
    },
    /// Without the path, which only matters on the computer that runs Nomi.
    ProjectFolderSet {
        project_id: String,
    },
    ProjectContextUpdated {
        project_id: String,
        revision: u64,
    },
    ProjectAgentAdded {
        project_id: String,
        agent_id: String,
    },
    ProjectMemberAdded {
        project_id: String,
        member_id: String,
    },
    ArtifactCreated {
        artifact_id: String,
        project_id: String,
        owner_id: String,
        owner_kind: ParticipantKind,
        title: String,
        kind: ArtifactKind,
    },
    ArtifactVersionCreated {
        artifact_id: String,
        version: u64,
        media_type: String,
        sha256: String,
        size_bytes: u64,
        provenance: ArtifactProvenance,
        input_artifacts: Vec<ArtifactInput>,
    },
    ArtifactApprovalRequested {
        approval_id: String,
        artifact_id: String,
        version: u64,
        requester_id: String,
        requester_kind: ParticipantKind,
    },
    ArtifactApprovalResolved {
        approval_id: String,
        artifact_id: String,
        version: u64,
        reviewer_id: String,
        decision: ArtifactApprovalDecision,
    },
    ArtifactExported {
        export_id: String,
        artifact_id: String,
        version: u64,
        exported_by: String,
    },
    TaskCreated {
        task_id: String,
        project_id: String,
        #[serde(default)]
        parent_task_id: Option<String>,
    },
    TaskAssigned {
        task_id: String,
        assignee: Option<TaskAssignee>,
    },
    TaskStatusChanged {
        task_id: String,
        from: TaskStatus,
        to: TaskStatus,
    },
    TaskDependencyAdded {
        task_id: String,
        depends_on_task_id: String,
    },
    ExecutionAttemptQueued {
        attempt_id: String,
        task_id: String,
        attempt_number: u32,
    },
    ExecutionClaimed {
        attempt_id: String,
        task_id: String,
        worker_id: String,
        lease_generation: u64,
        lease_expires_at_ms: u64,
        reclaimed: bool,
    },
    ExecutionLeaseRenewed {
        attempt_id: String,
        lease_generation: u64,
        lease_expires_at_ms: u64,
    },
    ExecutionCheckpointSaved {
        attempt_id: String,
        checkpoint_revision: u64,
    },
    ExecutionAttemptFinished {
        attempt_id: String,
        task_id: String,
        status: ExecutionAttemptStatus,
    },
    ExecutionAttemptAwaitingApproval {
        attempt_id: String,
        task_id: String,
        request_id: String,
    },
    ExecutionAttemptAwaitingChildren {
        attempt_id: String,
        task_id: String,
        child_task_id: String,
    },
    ExecutionAttemptResumed {
        attempt_id: String,
        task_id: String,
        reason: String,
    },
    MessagePosted {
        conversation_id: String,
        thread_id: String,
        message_id: String,
    },
    QueueUpdated {
        agent_id: String,
    },
    ApprovalRequested {
        request_id: String,
        agent_id: String,
        conversation_id: String,
        tool_name: String,
    },
    ApprovalResolved {
        request_id: String,
        decision: String,
    },
    PromptRequested {
        request_id: String,
        agent_id: String,
        conversation_id: String,
    },
    ChannelUpdated {
        channel_id: String,
    },
    ScoutConfigUpdated,
    FollowUpChanged {
        item_id: String,
    },
    RoutineUpdated {
        routine_id: String,
    },
    RoutineRunFinished {
        run_id: String,
        routine_id: String,
        status: String,
    },
    AutomationsChanged {
        project_id: String,
    },
    AutomationRunChanged {
        run_id: String,
        automation_id: String,
        status: AutomationRunStatus,
    },
    WorkflowUpdated {
        workflow_id: String,
        revision: u64,
    },
    WorkflowRunUpdated {
        run_id: String,
        workflow_id: String,
        status: String,
    },
    PluginsChanged {
        area: String,
    },
    MemoryChanged,
    ContextCompacted {
        agent_id: String,
        thread_id: String,
        before_tokens: u32,
        after_tokens: u32,
    },
    PairingChanged,
    ResyncRequired {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    AuthFailed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveNotification {
    AgentPhaseChanged {
        agent_id: String,
        conversation_id: String,
        thread_id: String,
        phase: AgentPhase,
        detail: Option<String>,
    },
    TextDelta {
        agent_id: String,
        conversation_id: String,
        thread_id: String,
        delta: String,
    },
    ThinkingDelta {
        agent_id: String,
        conversation_id: String,
        thread_id: String,
        delta: String,
    },
    SubagentUpdated {
        conversation_id: String,
        thread_id: String,
        subagent_id: String,
        title: String,
        status: String,
        step: Option<SubagentStep>,
        summary: Option<String>,
    },
    ContextUsageUpdated {
        agent_id: String,
        thread_id: String,
        used_tokens: u32,
        context_window: u32,
    },
    FollowUpAlert {
        item_id: String,
        title: String,
        agent_id: String,
    },
    ConnectionChanged {
        state: ConnectionState,
        error: Option<String>,
    },
    Log {
        level: String,
        target: String,
        message: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveFilter {
    pub conversation_id: Option<String>,
    pub include_logs: bool,
}
