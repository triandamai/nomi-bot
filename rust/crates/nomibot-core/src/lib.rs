//! Pure deterministic domain core for NomiBot.
//!
//! Zero I/O, zero async runtime, zero database drivers, and zero UI dependencies.
//! Both the native GPUI desktop app and the Compose Multiplatform mobile remote app
//! share these exact command, event, snapshot, and validation contracts.

pub mod automation;
pub mod command;
pub mod compaction;
pub mod content_blocks;
pub mod crew_package;
pub mod deliverable;
pub mod error;
pub mod event;
pub mod model;
pub mod overview;
pub mod plan;
pub mod plugin_manifest;
pub mod reducer;
pub mod snapshot;
pub mod usage;
pub mod workflow_graph;

pub use automation::*;
pub use command::{
    Command, CommandEnvelope, CommandOutcome, CommandResult, CURRENT_COMMAND_SCHEMA_VERSION,
    LEGACY_COMMAND_SCHEMA_VERSION, MAX_ARTIFACT_CONTENT_BYTES, MAX_MESSAGE_LEN,
    MAX_PROJECT_CONTEXT_LEN, MAX_PURPOSE_LEN,
};
pub use compaction::{
    compact_tool_results, conversation_chars, CompactionBlock, CompactionMessage, CompactionRole,
    ContextBudgetState, ContextCategoryBreakdown, CONTEXT_COMPACTION_THRESHOLD, KEEP_RECENT_ROUNDS,
    TURN_BUDGET_CHARS,
};
pub use content_blocks::{
    ApprovalStatus, AskQuestionItem, ContentBlock, SubagentStatus, SubagentStep, SubagentStepKind,
    TodoItem, TodoStatus,
};
pub use crew_package::*;
pub use deliverable::{
    escape_html, export_file_name, markdown_to_html, preview_excerpt, preview_kind, render_export,
    role_allows, slides_from_html, slides_to_html, split_slides, SlidePart, ArtifactAction, ArtifactExport,
    ArtifactExportFormat, ArtifactPreview, ArtifactPreviewKind, MAX_PREVIEW_CHARS,
};
pub use error::CoreError;
pub use event::{
    ConnectionState, DomainEvent, DomainEventEnvelope, LiveFilter, LiveNotification,
    CURRENT_EVENT_SCHEMA_VERSION, LEGACY_EVENT_SCHEMA_VERSION,
};
pub use model::*;
pub use overview::*;
pub use plan::*;
pub use plugin_manifest::{
    contains_probable_secret, is_valid_slug, mask_secrets_in_text, parse_deep_link,
    validate_custom_tool, validate_plugin_bundle, AgentTemplate, CustomToolKind,
    CustomToolManifest, DeepLink, PluginBundleManifest, SkillBundleEntry, SkillRef,
};
pub use reducer::{
    evaluate_tool_permission, extract_skill_tags, is_read_only_sql, is_within_alert_window,
    promises_work, rank_scout_today, should_retrieve_memories, ToolPermissionOutcome,
};
pub use snapshot::{
    AgentListSnapshot, AgentStatusSummary, ArtifactApprovalListSnapshot, ArtifactDetailSnapshot, ArtifactExportListSnapshot, ArtifactListSnapshot, ArtifactVersionSnapshot, ChannelListSnapshot, ConversationSnapshot, DepartmentDetailSnapshot, DepartmentListSnapshot, ExecutionAttemptDetailSnapshot, ExecutionAttemptView, HostStatusSnapshot, InstalledPluginView, MemoryExplorerSnapshot, OrganizationListSnapshot, PluginsStudioSnapshot, ProjectDetailSnapshot, ProjectFileSnapshot, ProjectFilesSnapshot, ProjectListSnapshot, RoutineRunView, ScoutDashboardSnapshot, SnapshotData, SnapshotQuery, SnapshotResponse, TaskDetailSnapshot, TaskExecutionHistorySnapshot, TaskListSnapshot, WorkflowListSnapshot, WorkflowRunView, WorkspaceOverviewSnapshot, MAX_PROJECT_FILES, MAX_PROJECT_FILE_CHARS,
};
pub use usage::*;
pub use workflow_graph::{
    validate_workflow_graph, WorkflowEdge, WorkflowEvery, WorkflowGraph, WorkflowNode,
    WorkflowNodeKind, WorkflowSchedule,
};
