use crate::automation::AutomationDraft;
use crate::error::CoreError;
use crate::model::{
    AgentDraft, AgentPatch, CrewMemberDraft, ApprovalDecision, AttachmentRef, ContextRef, ConversationTarget,
    FollowUpAction, IncomingMcpGrant, McpServerConfig, MemoryBackendConfig, MemoryDraft,
    ProviderConfig, QueueAction, RoutineSpec, ScoutConfigPatch, StopScope, TaskAssignee,
    TaskPriority, TaskStatus,
};
use crate::plan::{StudioSettings, TaskPlanDraft};
use crate::plugin_manifest::{
    contains_probable_secret, is_valid_slug, validate_custom_tool, validate_plugin_bundle,
    CustomToolManifest, PluginBundleManifest, SkillRef,
};
use crate::workflow_graph::{validate_workflow_graph, WorkflowGraph};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_MESSAGE_LEN: usize = 32_000;
pub const LEGACY_COMMAND_SCHEMA_VERSION: u16 = 1;
pub const CURRENT_COMMAND_SCHEMA_VERSION: u16 = 5;
pub const DELEGATION_COMMAND_SCHEMA_VERSION: u16 = 4;
pub const TASK_COMMAND_SCHEMA_VERSION: u16 = 3;
pub const MAX_TASK_TITLE_LEN: usize = 200;
pub const MAX_TASK_DESCRIPTION_LEN: usize = 20_000;
pub const MAX_PURPOSE_LEN: usize = 2_000;
pub const MAX_BRIEF_LEN: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandEnvelope {
    #[serde(default = "default_command_schema_version")]
    pub schema_version: u16,
    pub command_id: String,
    pub issued_at_ms: u64,
    pub host_id: Option<String>,
    pub command: Command,
}

fn default_command_schema_version() -> u16 {
    LEGACY_COMMAND_SCHEMA_VERSION
}

impl CommandEnvelope {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version == 0 || self.schema_version > CURRENT_COMMAND_SCHEMA_VERSION {
            return Err(CoreError::validation(
                Some("schema_version"),
                format!(
                    "Unsupported command schema version {}.",
                    self.schema_version
                ),
            ));
        }
        let minimum_schema_version = self.command.minimum_schema_version();
        if self.schema_version < minimum_schema_version {
            return Err(CoreError::validation(
                Some("schema_version"),
                format!("This command requires schema version {minimum_schema_version}."),
            ));
        }
        if self.command_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("command_id"),
                "Command ID is required.",
            ));
        }
        self.command.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub command_id: String,
    pub committed_seq: u64,
    pub result: CommandResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandResult {
    Ack,
    Created {
        id: String,
    },
    Revision {
        revision: u64,
    },
    MessageQueued {
        message_id: String,
        queue_item_id: String,
        thread_id: String,
    },
    PairingCode {
        code: String,
        expires_at_ms: u64,
    },
    TableQuery {
        columns: Vec<String>,
        rows: Vec<Value>,
        truncated: bool,
    },
    WorkflowStarted {
        run_id: String,
    },
    RoutineTriggered {
        run_id: String,
    },
    ExportedJson {
        payload: Value,
    },
    Compacted {
        before_tokens: u32,
        after_tokens: u32,
    },
    ArtifactCreated {
        artifact_id: String,
        version: u64,
    },
    ArtifactVersionCreated {
        artifact_id: String,
        version: u64,
    },
    ArtifactApproval {
        approval_id: String,
        status: crate::model::ArtifactApprovalStatus,
    },
    ArtifactExported {
        export: crate::deliverable::ArtifactExport,
        content: Vec<u8>,
    },
    ArtifactContent {
        artifact_id: String,
        version: u64,
        media_type: String,
        content: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    // Agents & Crew
    CreateAgent {
        draft: AgentDraft,
    },
    CreateCrewMember {
        draft: CrewMemberDraft,
    },
    UpdateAgent {
        agent_id: String,
        patch: AgentPatch,
    },
    DeleteAgent {
        agent_id: String,
    },
    ImportAgentTemplate {
        template_json: String,
    },
    ExportAgentTemplate {
        agent_id: String,
    },

    // Organizations and projects
    CreateOrganization {
        name: String,
    },
    /// Adds an optional example organization. Its plans wait until someone starts them.
    InstallReferenceOrganization {
        name: String,
    },
    DeleteOrganization {
        organization_id: String,
        /// Also delete crew created from templates that nothing else uses.
        remove_unused_crew: bool,
    },
    CreateDepartment {
        organization_id: String,
        name: String,
        description: String,
    },
    CreateProject {
        organization_id: String,
        department_id: Option<String>,
        name: String,
        description: String,
    },
    /// Creates a project with a type and a folder its whole crew works in.
    StartProject {
        draft: crate::model::ProjectDraft,
    },
    /// Gives a project made before folders existed one its whole crew works in.
    SetProjectFolder {
        project_id: String,
        folder: crate::model::ProjectFolder,
    },
    CreateTask {
        project_id: String,
        title: String,
        description: String,
        priority: TaskPriority,
        assignee: Option<TaskAssignee>,
    },
    CreateSubtask {
        parent_task_id: String,
        title: String,
        description: String,
        priority: TaskPriority,
        assignee: Option<TaskAssignee>,
    },
    DispatchReadySubtasks {
        parent_task_id: String,
    },
    AssignTask {
        task_id: String,
        assignee: Option<TaskAssignee>,
    },
    SetTaskStatus {
        task_id: String,
        status: TaskStatus,
    },
    AddTaskDependency {
        task_id: String,
        depends_on_task_id: String,
    },
    /// Creates a parent task and its steps together. Nothing runs until the plan starts.
    CreateTaskPlan {
        project_id: String,
        plan: TaskPlanDraft,
        start: bool,
    },
    StartTaskPlan {
        task_id: String,
    },
    SetProjectContext {
        project_id: String,
        expected_revision: u64,
        content: String,
    },
    AddDepartmentAgent {
        department_id: String,
        agent_id: String,
    },
    AddDepartmentMember {
        department_id: String,
        member_id: String,
        role: String,
    },
    AddProjectAgent {
        project_id: String,
        agent_id: String,
        role: String,
    },
    AddProjectMember {
        project_id: String,
        member_id: String,
        role: String,
    },
    CreateArtifact {
        project_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
        title: String,
        kind: crate::model::ArtifactKind,
        media_type: String,
        content: Vec<u8>,
        provenance: crate::model::ArtifactProvenance,
        input_artifacts: Vec<crate::model::ArtifactInput>,
    },
    CreateArtifactVersion {
        artifact_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
        media_type: String,
        content: Vec<u8>,
        provenance: crate::model::ArtifactProvenance,
        input_artifacts: Vec<crate::model::ArtifactInput>,
    },
    GetArtifactContent {
        artifact_id: String,
        version: u64,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
    },
    ExportArtifact {
        artifact_id: String,
        version: u64,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
        format: crate::deliverable::ArtifactExportFormat,
    },
    RequestArtifactApproval {
        artifact_id: String,
        version: u64,
        requester_id: String,
        requester_kind: crate::model::ParticipantKind,
    },
    ResolveArtifactApproval {
        approval_id: String,
        reviewer_id: String,
        reviewer_kind: crate::model::ParticipantKind,
        decision: crate::model::ArtifactApprovalDecision,
        note: Option<String>,
    },
    /// Asks the agent that made an artifact for a new version.
    RequestArtifactRevision {
        artifact_id: String,
        participant_id: String,
        participant_kind: crate::model::ParticipantKind,
        feedback: String,
    },

    /// Starts work from a plain request. Nomi picks the people and the steps.
    AssignWork {
        project_id: String,
        instruction: String,
    },
    /// Asks one crew member of a project. Nobody else works on it.
    AskCrewMember {
        project_id: String,
        agent_id: String,
        instruction: String,
    },
    /// Plans work from a plain request, and waits for a person to start it.
    ProposeWork {
        project_id: String,
        instruction: String,
    },
    /// Replaces the steps of a plan that has not started.
    UpdateTaskPlan {
        task_id: String,
        plan: TaskPlanDraft,
    },
    /// Carries on with a plan that failed or was stopped. Finished steps stay finished.
    ResumeTaskPlan {
        task_id: String,
    },

    // Studio
    InstallStudioCrew {
        project_id: String,
    },
    StartStudioProduction {
        project_id: String,
        kind: crate::model::ArtifactKind,
        title: String,
        brief: String,
    },
    UpdateStudioSettings {
        settings: StudioSettings,
    },

    // Shared crews
    /// Signs a project's crew and adds it to the local catalog. Returns the file to share.
    PublishCrew {
        project_id: String,
        slug: String,
        name: String,
        version: String,
        description: String,
        plan_task_ids: Vec<String>,
        based_on: Option<String>,
    },
    ImportCrewPackage {
        package: String,
    },
    InstallCrewPackage {
        digest: String,
        project_id: String,
    },

    // Automations
    SaveAutomation {
        automation: AutomationDraft,
    },
    DeleteAutomation {
        automation_id: String,
    },
    RunAutomationNow {
        automation_id: String,
    },
    ResolveAutomationRun {
        run_id: String,
        approve: bool,
    },
    ResolveWorkflowRun {
        run_id: String,
        approve: bool,
    },

    // Chat, Threads, Queue & Approvals
    SendMessage {
        target: ConversationTarget,
        text: String,
        #[serde(default)]
        attachments: Vec<AttachmentRef>,
        #[serde(default)]
        skill_tags: Vec<String>,
        #[serde(default)]
        context_refs: Vec<ContextRef>,
    },
    CreateThread {
        agent_id: String,
        title: String,
    },
    BranchThread {
        agent_id: String,
        from_message_id: String,
        title: Option<String>,
    },
    QueueControl {
        agent_id: String,
        item_id: Option<String>,
        action: QueueAction,
    },
    StopAgent {
        scope: StopScope,
    },
    ResolveApproval {
        request_id: String,
        decision: ApprovalDecision,
    },
    AnswerPrompt {
        request_id: String,
        answers: HashMap<String, Vec<String>>,
    },
    CompactContext {
        agent_id: String,
        thread_id: Option<String>,
    },

    // Shared Channels
    CreateChannel {
        name: String,
        topic: String,
        member_agent_ids: Vec<String>,
    },
    UpdateChannel {
        channel_id: String,
        name: Option<String>,
        topic: Option<String>,
        member_agent_ids: Option<Vec<String>>,
        archived: Option<bool>,
    },
    ReassignChannelOwner {
        channel_id: String,
        agent_id: String,
    },

    // The Scout
    UpdateScoutConfig {
        patch: ScoutConfigPatch,
    },
    ActOnFollowUp {
        item_id: String,
        action: FollowUpAction,
    },
    UpsertRoutine {
        routine: RoutineSpec,
    },
    DeleteRoutine {
        routine_id: String,
    },
    RunRoutineNow {
        routine_id: String,
        payload: Option<String>,
    },
    SaveWorkflow {
        graph: WorkflowGraph,
        expected_revision: Option<u64>,
    },
    DeleteWorkflow {
        workflow_id: String,
    },
    RunWorkflow {
        workflow_id: String,
        input: Value,
    },
    StopWorkflowRun {
        run_id: String,
    },

    // Pluggability (Providers, MCP, Tools, Skills, Context, Memory, Bundles)
    UpsertProvider {
        provider: ProviderConfig,
    },
    DeleteProvider {
        provider_id: String,
    },
    UpsertMcpServer {
        config: McpServerConfig,
    },
    DeleteMcpServer {
        server_id: String,
    },
    UpsertCustomTool {
        manifest: CustomToolManifest,
    },
    DeleteCustomTool {
        tool_id: String,
    },
    InstallSkill {
        slug: String,
        skill_md: String,
        #[serde(default)]
        references: Vec<SkillRef>,
        #[serde(default)]
        agent_id: Option<String>,
    },
    ToggleSkill {
        slug: String,
        agent_id: Option<String>,
        enabled: bool,
    },
    DeleteSkill {
        slug: String,
        agent_id: Option<String>,
    },
    InstallPluginBundle {
        bundle: PluginBundleManifest,
        grant_preview_ack: bool,
    },
    UninstallPluginBundle {
        slug: String,
    },
    UpsertMcpServerGrant {
        grant: IncomingMcpGrant,
    },
    RevokeMcpServerGrant {
        grant_id: String,
    },
    UpsertMemory {
        draft: MemoryDraft,
    },
    DeleteMemory {
        memory_id: String,
    },
    ConfigureMemoryBackend {
        config: MemoryBackendConfig,
    },
    ConfigureContextProvider {
        provider_id: String,
        enabled: bool,
        priority: Option<u32>,
        token_budget: Option<u32>,
        config: Option<Value>,
    },

    // Host Pairing & Agent Tables
    GeneratePairingToken {
        label: Option<String>,
    },
    RevokePairedDevice {
        device_id: String,
    },
    QueryAgentTable {
        agent_id: String,
        sql: String,
    },
    AcceptSkillSuggestion {
        message_id: String,
        slug: String,
        skill_md: String,
    },
}

impl Command {
    /// The participant this command claims to act as, for commands that take one.
    pub fn acting_participant(&self) -> Option<(&str, crate::model::ParticipantKind)> {
        match self {
            Self::CreateArtifact {
                participant_id,
                participant_kind,
                ..
            }
            | Self::CreateArtifactVersion {
                participant_id,
                participant_kind,
                ..
            }
            | Self::GetArtifactContent {
                participant_id,
                participant_kind,
                ..
            }
            | Self::ExportArtifact {
                participant_id,
                participant_kind,
                ..
            }
            | Self::RequestArtifactRevision {
                participant_id,
                participant_kind,
                ..
            }
            | Self::RequestArtifactApproval {
                requester_id: participant_id,
                requester_kind: participant_kind,
                ..
            }
            | Self::ResolveArtifactApproval {
                reviewer_id: participant_id,
                reviewer_kind: participant_kind,
                ..
            } => Some((participant_id, *participant_kind)),
            _ => None,
        }
    }

    /// Whether this names a folder, or downloads with the accounts, of the computer that runs Nomi.
    pub fn names_host_folder(&self) -> bool {
        match self {
            Self::StartProject {
                draft: crate::model::ProjectDraft { folder, .. },
            }
            | Self::SetProjectFolder { folder, .. } => {
                folder.host_path().is_some()
                    || matches!(folder, crate::model::ProjectFolder::Repository { .. })
            }
            _ => false,
        }
    }

    fn minimum_schema_version(&self) -> u16 {
        match self {
            Self::CreateCrewMember { .. }
            | Self::StartProject { .. }
            | Self::SetProjectFolder { .. }
            | Self::ExportArtifact { .. }
            | Self::InstallReferenceOrganization { .. }
            | Self::DeleteOrganization { .. }
            | Self::CreateTaskPlan { .. }
            | Self::StartTaskPlan { .. }
            | Self::RequestArtifactRevision { .. }
            | Self::InstallStudioCrew { .. }
            | Self::StartStudioProduction { .. }
            | Self::UpdateStudioSettings { .. }
            | Self::AssignWork { .. }
            | Self::AskCrewMember { .. }
            | Self::ProposeWork { .. }
            | Self::UpdateTaskPlan { .. }
            | Self::ResumeTaskPlan { .. }
            | Self::PublishCrew { .. }
            | Self::ImportCrewPackage { .. }
            | Self::InstallCrewPackage { .. }
            | Self::SaveAutomation { .. }
            | Self::DeleteAutomation { .. }
            | Self::RunAutomationNow { .. }
            | Self::ResolveAutomationRun { .. }
            | Self::StopWorkflowRun { .. }
            | Self::ResolveWorkflowRun { .. } => 5,
            Self::CreateArtifact { .. }
            | Self::CreateArtifactVersion { .. }
            | Self::RequestArtifactApproval { .. }
            | Self::ResolveArtifactApproval { .. }
            | Self::GetArtifactContent { .. } => 4,
            Self::CreateTask { .. }
            | Self::AssignTask { .. }
            | Self::SetTaskStatus { .. }
            | Self::AddTaskDependency { .. } => TASK_COMMAND_SCHEMA_VERSION,
            Self::CreateSubtask { .. } => DELEGATION_COMMAND_SCHEMA_VERSION,
            Self::DispatchReadySubtasks { .. } => DELEGATION_COMMAND_SCHEMA_VERSION,
            Self::CreateOrganization { .. }
            | Self::CreateDepartment { .. }
            | Self::CreateProject { .. }
            | Self::SetProjectContext { .. }
            | Self::AddDepartmentAgent { .. }
            | Self::AddDepartmentMember { .. }
            | Self::AddProjectAgent { .. }
            | Self::AddProjectMember { .. } => 2,
            _ => LEGACY_COMMAND_SCHEMA_VERSION,
        }
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        match self {
            Self::CreateAgent { draft } => validate_agent_name(&draft.name),
            Self::CreateCrewMember { draft } => {
                validate_agent_name(&draft.name)?;
                if draft.purpose.chars().count() > MAX_PURPOSE_LEN {
                    return Err(CoreError::validation(
                        Some("purpose"),
                        "Describe the crew member in 2,000 characters or fewer.",
                    ));
                }
                Ok(())
            }
            Self::UpdateAgent { agent_id, patch } => {
                require_non_empty("agent_id", agent_id)?;
                if let Some(name) = &patch.name {
                    if name.trim().is_empty() {
                        return Err(CoreError::validation(
                            Some("name"),
                            "Agent name cannot be empty.",
                        ));
                    }
                }
                Ok(())
            }
            Self::DeleteAgent { agent_id } => require_non_empty("agent_id", agent_id),
            Self::ImportAgentTemplate { template_json } => {
                if template_json.trim().is_empty() {
                    return Err(CoreError::validation(
                        Some("template_json"),
                        "Template content is empty.",
                    ));
                }
                Ok(())
            }
            Self::ExportAgentTemplate { agent_id } => require_non_empty("agent_id", agent_id),
            Self::CreateOrganization { name } | Self::InstallReferenceOrganization { name } => {
                validate_named_value("name", name, 100)
            }
            Self::DeleteOrganization {
                organization_id, ..
            } => require_non_empty("organization_id", organization_id),
            Self::CreateDepartment {
                organization_id,
                name,
                description,
            } => {
                require_non_empty("organization_id", organization_id)?;
                validate_named_value("name", name, 100)?;
                validate_text_limit("description", description, 2_000)
            }
            Self::CreateProject {
                organization_id,
                department_id,
                name,
                description,
            } => validate_project(organization_id, department_id.as_deref(), name, description),
            Self::SetProjectFolder { folder, .. } => match folder {
                crate::model::ProjectFolder::Repository { .. } => Err(CoreError::validation(
                    Some("folder"),
                    "Start a new project to copy a repository.",
                )),
                _ => folder.validate(),
            },
            Self::StartProject { draft } => {
                validate_project(
                    &draft.organization_id,
                    draft.department_id.as_deref(),
                    &draft.name,
                    &draft.description,
                )?;
                if let crate::model::ProjectFolder::Repository { url, .. } = &draft.folder {
                    if !crate::model::is_repository_address(url) {
                        return Err(CoreError::validation(
                            Some("repository"),
                            "Use an address like https://github.com/name/project, without a password in it.",
                        ));
                    }
                }
                draft.folder.validate()
            }
            Self::CreateTask {
                project_id,
                title,
                description,
                assignee,
                ..
            } => {
                require_non_empty("project_id", project_id)?;
                validate_named_value("title", title, MAX_TASK_TITLE_LEN)?;
                validate_text_limit("description", description, MAX_TASK_DESCRIPTION_LEN)?;
                if let Some(assignee) = assignee {
                    require_non_empty("assignee_id", &assignee.participant_id)?;
                }
                Ok(())
            }
            Self::CreateSubtask {
                parent_task_id,
                title,
                description,
                assignee,
                ..
            } => {
                require_non_empty("parent_task_id", parent_task_id)?;
                validate_named_value("title", title, MAX_TASK_TITLE_LEN)?;
                validate_text_limit("description", description, MAX_TASK_DESCRIPTION_LEN)?;
                if let Some(assignee) = assignee {
                    require_non_empty("assignee_id", &assignee.participant_id)?;
                }
                Ok(())
            }
            Self::DispatchReadySubtasks { parent_task_id } => {
                require_non_empty("parent_task_id", parent_task_id)
            }
            Self::AssignTask { task_id, assignee } => {
                require_non_empty("task_id", task_id)?;
                if let Some(assignee) = assignee {
                    require_non_empty("assignee_id", &assignee.participant_id)?;
                }
                Ok(())
            }
            Self::SetTaskStatus { task_id, .. } => require_non_empty("task_id", task_id),
            Self::AddTaskDependency {
                task_id,
                depends_on_task_id,
            } => {
                require_non_empty("task_id", task_id)?;
                require_non_empty("depends_on_task_id", depends_on_task_id)?;
                if task_id == depends_on_task_id {
                    return Err(CoreError::validation(
                        Some("depends_on_task_id"),
                        "A task cannot depend on itself.",
                    ));
                }
                Ok(())
            }
            Self::CreateTaskPlan {
                project_id, plan, ..
            } => {
                require_non_empty("project_id", project_id)?;
                plan.validate()
            }
            Self::UpdateTaskPlan { task_id, plan } => {
                require_non_empty("task_id", task_id)?;
                plan.validate()
            }
            Self::ResumeTaskPlan { task_id } => require_non_empty("task_id", task_id),
            Self::AssignWork {
                project_id,
                instruction,
            }
            | Self::ProposeWork {
                project_id,
                instruction,
            } => {
                require_non_empty("project_id", project_id)?;
                validate_named_value("instruction", instruction, MAX_BRIEF_LEN)
            }
            Self::AskCrewMember {
                project_id,
                agent_id,
                instruction,
            } => {
                require_non_empty("project_id", project_id)?;
                require_non_empty("agent_id", agent_id)?;
                validate_named_value("instruction", instruction, MAX_BRIEF_LEN)
            }
            Self::PublishCrew { project_id, .. } => require_non_empty("project_id", project_id),
            Self::ImportCrewPackage { package } => require_non_empty("package", package),
            Self::InstallCrewPackage { digest, project_id } => {
                require_non_empty("digest", digest)?;
                require_non_empty("project_id", project_id)
            }
            Self::SaveAutomation { automation } => automation.validate(),
            Self::DeleteAutomation { automation_id } | Self::RunAutomationNow { automation_id } => {
                require_non_empty("automation_id", automation_id)
            }
            Self::ResolveAutomationRun { run_id, .. }
            | Self::StopWorkflowRun { run_id }
            | Self::ResolveWorkflowRun { run_id, .. } => require_non_empty("run_id", run_id),
            Self::StartTaskPlan { task_id } => require_non_empty("task_id", task_id),
            Self::RequestArtifactRevision {
                artifact_id,
                participant_id,
                feedback,
                ..
            } => {
                require_non_empty("artifact_id", artifact_id)?;
                require_non_empty("participant_id", participant_id)?;
                validate_named_value("feedback", feedback, MAX_BRIEF_LEN)
            }
            Self::InstallStudioCrew { project_id } => require_non_empty("project_id", project_id),
            Self::StartStudioProduction {
                project_id,
                title,
                brief,
                ..
            } => {
                require_non_empty("project_id", project_id)?;
                validate_named_value("title", title, 150)?;
                validate_named_value("brief", brief, MAX_BRIEF_LEN)
            }
            Self::UpdateStudioSettings { settings } => {
                validate_named_value("image_provider_id", &settings.image_provider_id, 100)?;
                validate_named_value("image_model", &settings.image_model, 100)?;
                validate_named_value("audio_provider_id", &settings.audio_provider_id, 100)?;
                validate_named_value("audio_model", &settings.audio_model, 100)?;
                validate_named_value("voice", &settings.voice, 100)
            }
            Self::SetProjectContext {
                project_id,
                content,
                ..
            } => {
                require_non_empty("project_id", project_id)?;
                if content.chars().count() > MAX_PROJECT_CONTEXT_LEN {
                    return Err(CoreError::validation(
                        Some("content"),
                        format!("Project context must be {MAX_PROJECT_CONTEXT_LEN} characters or fewer."),
                    ));
                }
                Ok(())
            }
            Self::AddDepartmentAgent {
                department_id,
                agent_id,
            } => {
                require_non_empty("department_id", department_id)?;
                require_non_empty("agent_id", agent_id)
            }
            Self::AddDepartmentMember {
                department_id,
                member_id,
                role,
            } => {
                require_non_empty("department_id", department_id)?;
                require_non_empty("member_id", member_id)?;
                validate_named_value("role", role, 80)
            }
            Self::AddProjectAgent {
                project_id,
                agent_id,
                role,
            } => {
                require_non_empty("project_id", project_id)?;
                require_non_empty("agent_id", agent_id)?;
                validate_named_value("role", role, 80)
            }
            Self::AddProjectMember {
                project_id,
                member_id,
                role,
            } => {
                require_non_empty("project_id", project_id)?;
                require_non_empty("member_id", member_id)?;
                validate_named_value("role", role, 80)
            }
            Self::CreateArtifact {
                project_id,
                participant_id,
                title,
                media_type,
                content,
                ..
            } => {
                require_non_empty("project_id", project_id)?;
                require_non_empty("participant_id", participant_id)?;
                validate_named_value("title", title, 200)?;
                validate_artifact_command_content(media_type, content)
            }
            Self::CreateArtifactVersion {
                artifact_id,
                participant_id,
                media_type,
                content,
                ..
            } => {
                require_non_empty("artifact_id", artifact_id)?;
                require_non_empty("participant_id", participant_id)?;
                validate_artifact_command_content(media_type, content)
            }
            Self::GetArtifactContent {
                artifact_id,
                version,
                participant_id,
                ..
            }
            | Self::ExportArtifact {
                artifact_id,
                version,
                participant_id,
                ..
            } => {
                require_non_empty("artifact_id", artifact_id)?;
                require_non_empty("participant_id", participant_id)?;
                if *version == 0 {
                    return Err(CoreError::validation(
                        Some("version"),
                        "Artifact version must be positive.",
                    ));
                }
                Ok(())
            }
            Self::RequestArtifactApproval {
                artifact_id,
                version,
                requester_id,
                ..
            } => {
                require_non_empty("artifact_id", artifact_id)?;
                require_non_empty("requester_id", requester_id)?;
                if *version == 0 {
                    return Err(CoreError::validation(
                        Some("version"),
                        "Artifact version must be positive.",
                    ));
                }
                Ok(())
            }
            Self::ResolveArtifactApproval {
                approval_id,
                reviewer_id,
                note,
                ..
            } => {
                require_non_empty("approval_id", approval_id)?;
                require_non_empty("reviewer_id", reviewer_id)?;
                if note
                    .as_ref()
                    .is_some_and(|value| value.chars().count() > 2_000)
                {
                    return Err(CoreError::validation(
                        Some("note"),
                        "Approval note must be 2,000 characters or fewer.",
                    ));
                }
                Ok(())
            }
            Self::SendMessage {
                text, attachments, ..
            } => {
                if text.trim().is_empty() && attachments.is_empty() {
                    return Err(CoreError::validation(
                        Some("text"),
                        "Write a message or attach a file.",
                    ));
                }
                if text.chars().count() > MAX_MESSAGE_LEN {
                    return Err(CoreError::validation(
                        Some("text"),
                        format!("Message must be {MAX_MESSAGE_LEN} characters or fewer."),
                    ));
                }
                Ok(())
            }
            Self::CreateThread { agent_id, title } => {
                require_non_empty("agent_id", agent_id)?;
                require_non_empty("title", title)
            }
            Self::BranchThread {
                agent_id,
                from_message_id,
                ..
            } => {
                require_non_empty("agent_id", agent_id)?;
                require_non_empty("from_message_id", from_message_id)
            }
            Self::QueueControl { agent_id, .. } => require_non_empty("agent_id", agent_id),
            Self::StopAgent { .. } => Ok(()),
            Self::ResolveApproval { request_id, .. } => require_non_empty("request_id", request_id),
            Self::AnswerPrompt {
                request_id,
                answers,
            } => {
                require_non_empty("request_id", request_id)?;
                if answers.is_empty() {
                    return Err(CoreError::validation(
                        Some("answers"),
                        "Provide at least one answer.",
                    ));
                }
                Ok(())
            }
            Self::CompactContext { agent_id, .. } => require_non_empty("agent_id", agent_id),
            Self::CreateChannel {
                name,
                member_agent_ids,
                ..
            } => {
                require_non_empty("name", name)?;
                if member_agent_ids.is_empty() {
                    return Err(CoreError::validation(
                        Some("member_agent_ids"),
                        "Select at least one agent for the channel.",
                    ));
                }
                Ok(())
            }
            Self::UpdateChannel { channel_id, .. } => require_non_empty("channel_id", channel_id),
            Self::ReassignChannelOwner {
                channel_id,
                agent_id,
            } => {
                require_non_empty("channel_id", channel_id)?;
                require_non_empty("agent_id", agent_id)
            }
            Self::UpdateScoutConfig { patch } => {
                if let Some(h) = patch.alert_window_start_hour {
                    if h > 23 {
                        return Err(CoreError::validation(
                            Some("alert_window_start_hour"),
                            "Hour must be 0-23.",
                        ));
                    }
                }
                if let Some(h) = patch.alert_window_end_hour {
                    if h > 23 {
                        return Err(CoreError::validation(
                            Some("alert_window_end_hour"),
                            "Hour must be 0-23.",
                        ));
                    }
                }
                if let Some(cap) = patch.daily_review_cap {
                    if cap == 0 || cap > 200 {
                        return Err(CoreError::validation(
                            Some("daily_review_cap"),
                            "Daily review cap must be 1-200.",
                        ));
                    }
                }
                Ok(())
            }
            Self::ActOnFollowUp { item_id, .. } => require_non_empty("item_id", item_id),
            Self::UpsertRoutine { routine } => {
                require_non_empty("agent_id", &routine.agent_id)?;
                require_non_empty("name", &routine.name)?;
                require_non_empty("prompt", &routine.prompt)
            }
            Self::DeleteRoutine { routine_id } => require_non_empty("routine_id", routine_id),
            Self::RunRoutineNow { routine_id, .. } => require_non_empty("routine_id", routine_id),
            Self::SaveWorkflow { graph, .. } => validate_workflow_graph(graph),
            Self::DeleteWorkflow { workflow_id } => require_non_empty("workflow_id", workflow_id),
            Self::RunWorkflow { workflow_id, .. } => require_non_empty("workflow_id", workflow_id),
            Self::UpsertProvider { provider } => {
                require_non_empty("id", &provider.id)?;
                require_non_empty("label", &provider.label)?;
                require_non_empty("default_model", &provider.default_model)
            }
            Self::DeleteProvider { provider_id } => require_non_empty("provider_id", provider_id),
            Self::UpsertMcpServer { config } => {
                require_non_empty("name", &config.name)?;
                match config.transport {
                    crate::model::McpTransport::Http => {
                        let url = config.url.as_deref().unwrap_or("").trim();
                        if !(url.starts_with("https://") || url.starts_with("http://")) {
                            return Err(CoreError::validation(
                                Some("url"),
                                "HTTP MCP server requires an http:// or https:// URL.",
                            ));
                        }
                    }
                    crate::model::McpTransport::Stdio => {
                        if config.command.as_deref().unwrap_or("").trim().is_empty() {
                            return Err(CoreError::validation(
                                Some("command"),
                                "Stdio MCP server requires a command.",
                            ));
                        }
                    }
                }
                Ok(())
            }
            Self::DeleteMcpServer { server_id } => require_non_empty("server_id", server_id),
            Self::UpsertCustomTool { manifest } => validate_custom_tool(manifest),
            Self::DeleteCustomTool { tool_id } => require_non_empty("tool_id", tool_id),
            Self::InstallSkill { slug, skill_md, .. } => {
                if !is_valid_slug(slug) {
                    return Err(CoreError::validation(Some("slug"), "Invalid skill slug."));
                }
                if skill_md.trim().is_empty() {
                    return Err(CoreError::validation(
                        Some("skill_md"),
                        "SKILL.md content is required.",
                    ));
                }
                if contains_probable_secret(skill_md) {
                    return Err(CoreError::validation(
                        Some("skill_md"),
                        "SKILL.md appears to contain a secret key. Move secrets to the secret store.",
                    ));
                }
                Ok(())
            }
            Self::ToggleSkill { slug, .. } | Self::DeleteSkill { slug, .. } => {
                require_non_empty("slug", slug)
            }
            Self::InstallPluginBundle {
                bundle,
                grant_preview_ack,
            } => {
                if !grant_preview_ack {
                    return Err(CoreError::permission_denied(
                        "Review and confirm plugin permissions before installing.",
                    ));
                }
                validate_plugin_bundle(bundle)
            }
            Self::UninstallPluginBundle { slug } => require_non_empty("slug", slug),
            Self::UpsertMcpServerGrant { grant } => {
                require_non_empty("client_name", &grant.client_name)
            }
            Self::RevokeMcpServerGrant { grant_id } => require_non_empty("grant_id", grant_id),
            Self::UpsertMemory { draft } => {
                require_non_empty("content", &draft.content)?;
                if draft.content.chars().count() > 2_000 {
                    return Err(CoreError::validation(
                        Some("content"),
                        "Memory must be 2,000 characters or fewer.",
                    ));
                }
                Ok(())
            }
            Self::DeleteMemory { memory_id } => require_non_empty("memory_id", memory_id),
            Self::ConfigureMemoryBackend { config } => {
                if !(0.0..=1.0).contains(&config.min_similarity) {
                    return Err(CoreError::validation(
                        Some("min_similarity"),
                        "Minimum similarity must be 0.0-1.0.",
                    ));
                }
                if config.token_budget < 100 || config.token_budget > 16_000 {
                    return Err(CoreError::validation(
                        Some("token_budget"),
                        "Token budget must be 100-16,000.",
                    ));
                }
                Ok(())
            }
            Self::ConfigureContextProvider { provider_id, .. } => {
                require_non_empty("provider_id", provider_id)
            }
            Self::GeneratePairingToken { .. } => Ok(()),
            Self::RevokePairedDevice { device_id } => require_non_empty("device_id", device_id),
            Self::QueryAgentTable { agent_id, sql } => {
                require_non_empty("agent_id", agent_id)?;
                require_non_empty("sql", sql)
            }
            Self::AcceptSkillSuggestion {
                message_id,
                slug,
                skill_md,
            } => {
                require_non_empty("message_id", message_id)?;
                if !is_valid_slug(slug) {
                    return Err(CoreError::validation(Some("slug"), "Invalid skill slug."));
                }
                require_non_empty("skill_md", skill_md)
            }
        }
    }
}

pub const MAX_PROJECT_CONTEXT_LEN: usize = 32_000;

pub const MAX_ARTIFACT_CONTENT_BYTES: usize = 4 * 1024 * 1024;

fn validate_artifact_command_content(media_type: &str, content: &[u8]) -> Result<(), CoreError> {
    require_non_empty("media_type", media_type)?;
    if media_type.chars().count() > 255 {
        return Err(CoreError::validation(
            Some("media_type"),
            "Media type must be 255 characters or fewer.",
        ));
    }
    if content.is_empty() {
        return Err(CoreError::validation(
            Some("content"),
            "Artifact content cannot be empty.",
        ));
    }
    if content.len() > MAX_ARTIFACT_CONTENT_BYTES {
        return Err(CoreError::validation(
            Some("content"),
            "Artifact content exceeds the 4 MiB command limit.",
        ));
    }
    Ok(())
}

fn validate_project(
    organization_id: &str,
    department_id: Option<&str>,
    name: &str,
    description: &str,
) -> Result<(), CoreError> {
    require_non_empty("organization_id", organization_id)?;
    if let Some(department_id) = department_id {
        require_non_empty("department_id", department_id)?;
    }
    validate_named_value("name", name, 120)?;
    validate_text_limit("description", description, 2_000)
}

fn validate_named_value(field: &str, value: &str, max_chars: usize) -> Result<(), CoreError> {
    require_non_empty(field, value)?;
    if value.chars().count() > max_chars {
        return Err(CoreError::validation(
            Some(field),
            format!("{field} must be {max_chars} characters or fewer."),
        ));
    }
    Ok(())
}

fn validate_text_limit(field: &str, value: &str, max_chars: usize) -> Result<(), CoreError> {
    if value.chars().count() > max_chars {
        return Err(CoreError::validation(
            Some(field),
            format!("{field} must be {max_chars} characters or fewer."),
        ));
    }
    Ok(())
}

fn require_non_empty(field: &str, value: &str) -> Result<(), CoreError> {
    if value.trim().is_empty() {
        Err(CoreError::validation(
            Some(field),
            format!("{field} is required."),
        ))
    } else {
        Ok(())
    }
}

fn validate_agent_name(name: &str) -> Result<(), CoreError> {
    let problem = if name.trim().is_empty() {
        "Agent name is required."
    } else if name.chars().count() > 64 {
        "Agent name must be 64 characters or fewer."
    } else {
        return Ok(());
    };
    Err(CoreError::validation(Some("name"), problem))
}
