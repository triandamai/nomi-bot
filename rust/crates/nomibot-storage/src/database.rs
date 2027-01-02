use nomibot_core::CoreError;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const CURRENT_SCHEMA_VERSION: i32 = 16;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS domain_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp_ms INTEGER NOT NULL,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS agents (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    title TEXT NOT NULL,
    avatar_seed TEXT NOT NULL,
    accent_color TEXT NOT NULL,
    system_soul TEXT NOT NULL,
    base_soul_id TEXT,
    workspace_dir TEXT NOT NULL,
    runtime_kind TEXT NOT NULL,
    acp_flavor TEXT,
    acp_command TEXT,
    provider_id TEXT NOT NULL,
    model_id TEXT NOT NULL,
    permission_level TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    uses_memory INTEGER NOT NULL DEFAULT 1,
    max_tool_turns INTEGER NOT NULL DEFAULT 12,
    enabled_tools_json TEXT NOT NULL DEFAULT '[]',
    enabled_mcp_servers_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS threads (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    title TEXT NOT NULL,
    is_main INTEGER NOT NULL DEFAULT 0,
    parent_thread_id TEXT,
    branched_from_message_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_threads_agent ON threads(agent_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    role TEXT NOT NULL,
    sender_name TEXT NOT NULL,
    sender_agent_id TEXT,
    text TEXT NOT NULL,
    blocks_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, thread_id, created_at_ms ASC);

CREATE TABLE IF NOT EXISTS message_queue (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    sender TEXT NOT NULL,
    preview TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    position INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_queue_agent ON message_queue(agent_id, status, position ASC);

CREATE TABLE IF NOT EXISTS approvals (
    request_id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    summary TEXT NOT NULL,
    target_path TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    decision TEXT,
    created_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS delegations (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    from_agent_id TEXT NOT NULL,
    to_agent_id TEXT NOT NULL,
    task TEXT NOT NULL,
    fan_in_group_id TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    result TEXT,
    error TEXT,
    created_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS channels (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    topic TEXT NOT NULL DEFAULT '',
    owner_agent_id TEXT,
    member_agent_ids_json TEXT NOT NULL DEFAULT '[]',
    archived INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS memories (
    id TEXT PRIMARY KEY,
    content TEXT NOT NULL,
    kind TEXT NOT NULL,
    scope TEXT NOT NULL,
    scope_id TEXT,
    embedding BLOB,
    weight REAL NOT NULL DEFAULT 1.0,
    pinned INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    last_used_at_ms INTEGER
);
CREATE INDEX IF NOT EXISTS idx_memories_scope ON memories(scope, scope_id, archived);

CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
    id UNINDEXED,
    content,
    kind
);

CREATE TABLE IF NOT EXISTS chat_episodes (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    up_to_message_id TEXT,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS file_ledger (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    path TEXT NOT NULL,
    action TEXT NOT NULL,
    note TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS providers (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    kind TEXT NOT NULL,
    base_url TEXT NOT NULL,
    default_model TEXT NOT NULL,
    api_key_secret TEXT,
    api_key_inline TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS mcp_servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    transport TEXT NOT NULL,
    url TEXT,
    command TEXT,
    args_json TEXT NOT NULL DEFAULT '[]',
    cwd TEXT,
    env_keys_json TEXT NOT NULL DEFAULT '[]',
    headers_json TEXT NOT NULL DEFAULT '{}',
    bearer_secret_key TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    discovered_tools INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS mcp_grants (
    id TEXT PRIMARY KEY,
    client_name TEXT NOT NULL,
    token_hash TEXT,
    preset TEXT NOT NULL,
    allowed_agent_ids_json TEXT NOT NULL DEFAULT '[]',
    allowed_workflow_ids_json TEXT NOT NULL DEFAULT '[]',
    daily_call_limit INTEGER NOT NULL DEFAULT 200,
    calls_used_today INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS custom_tools (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    manifest_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS skills (
    key TEXT PRIMARY KEY,
    slug TEXT NOT NULL,
    agent_id TEXT,
    source_root TEXT NOT NULL,
    skill_md TEXT NOT NULL,
    references_json TEXT NOT NULL DEFAULT '[]',
    sha256 TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS installed_plugins (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    description TEXT NOT NULL,
    bundle_json TEXT NOT NULL,
    installed_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS context_providers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 100,
    token_budget INTEGER NOT NULL DEFAULT 1000,
    config_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS routines (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    name TEXT NOT NULL,
    prompt TEXT NOT NULL,
    trigger_kind TEXT NOT NULL,
    schedule TEXT NOT NULL,
    check_script TEXT,
    quiet_run INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    flow_targets_json TEXT NOT NULL DEFAULT '[]',
    last_run_at_ms INTEGER,
    last_status TEXT
);

CREATE TABLE IF NOT EXISTS routine_runs (
    id TEXT PRIMARY KEY,
    routine_id TEXT NOT NULL,
    status TEXT NOT NULL,
    check_triggered INTEGER NOT NULL DEFAULT 1,
    summary TEXT NOT NULL DEFAULT '',
    started_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS follow_ups (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    thread_id TEXT,
    source_message_id TEXT,
    topic TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL,
    draft_reply TEXT,
    status TEXT NOT NULL DEFAULT 'open',
    pinned INTEGER NOT NULL DEFAULT 0,
    due_at_ms INTEGER,
    snoozed_until_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflows (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    revision INTEGER NOT NULL DEFAULT 1,
    graph_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_versions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workflow_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    graph_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_runs (
    id TEXT PRIMARY KEY,
    workflow_id TEXT NOT NULL,
    status TEXT NOT NULL,
    current_node TEXT,
    output_json TEXT,
    started_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER
);

CREATE TABLE IF NOT EXISTS paired_devices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    paired_at_ms INTEGER NOT NULL,
    last_seen_at_ms INTEGER NOT NULL,
    revoked INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS pairing_codes (
    code TEXT PRIMARY KEY,
    label TEXT,
    expires_at_ms INTEGER NOT NULL,
    used INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS always_allowed_tools (
    agent_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    PRIMARY KEY (agent_id, tool_name)
);

CREATE TABLE IF NOT EXISTS scout_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    config_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS memory_backend_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    config_json TEXT NOT NULL
);
"#;

const MIGRATION_V2: &str = r#"
CREATE TABLE IF NOT EXISTS organizations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS organization_members (
    organization_id TEXT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member')),
    joined_at_ms INTEGER NOT NULL,
    PRIMARY KEY (organization_id, member_id)
);

CREATE TABLE IF NOT EXISTS departments (
    id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    UNIQUE (organization_id, name),
    UNIQUE (id, organization_id)
);
CREATE INDEX IF NOT EXISTS idx_departments_org ON departments(organization_id, created_at_ms);

CREATE TABLE IF NOT EXISTS department_agents (
    department_id TEXT NOT NULL REFERENCES departments(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    joined_at_ms INTEGER NOT NULL,
    PRIMARY KEY (department_id, agent_id)
);

CREATE TABLE IF NOT EXISTS department_members (
    department_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    role TEXT NOT NULL,
    joined_at_ms INTEGER NOT NULL,
    PRIMARY KEY (department_id, member_id),
    FOREIGN KEY (department_id, organization_id) REFERENCES departments(id, organization_id) ON DELETE CASCADE,
    FOREIGN KEY (organization_id, member_id) REFERENCES organization_members(organization_id, member_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    department_id TEXT REFERENCES departments(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    UNIQUE (organization_id, name),
    UNIQUE (id, organization_id)
);
CREATE INDEX IF NOT EXISTS idx_projects_org ON projects(organization_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS project_contexts (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK (revision > 0),
    content TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS project_agents (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    joined_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, agent_id)
);

CREATE TABLE IF NOT EXISTS project_members (
    project_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    role TEXT NOT NULL,
    joined_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, member_id),
    FOREIGN KEY (project_id, organization_id) REFERENCES projects(id, organization_id) ON DELETE CASCADE,
    FOREIGN KEY (organization_id, member_id) REFERENCES organization_members(organization_id, member_id) ON DELETE CASCADE
);
"#;

const MIGRATION_V3: &str = r#"
ALTER TABLE domain_events ADD COLUMN event_id TEXT;
ALTER TABLE domain_events ADD COLUMN correlation_id TEXT;
ALTER TABLE domain_events ADD COLUMN causation_id TEXT;
UPDATE domain_events SET event_id = 'legacy-' || seq WHERE event_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_domain_events_event_id ON domain_events(event_id);
CREATE INDEX IF NOT EXISTS idx_domain_events_correlation ON domain_events(correlation_id, seq);

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL CHECK (status IN ('pending', 'in_progress', 'succeeded', 'failed', 'cancelled')),
    priority TEXT NOT NULL CHECK (priority IN ('low', 'normal', 'high', 'urgent')),
    assignee_kind TEXT CHECK (assignee_kind IS NULL OR assignee_kind IN ('organization_member', 'agent')),
    assignee_id TEXT,
    created_by TEXT NOT NULL,
    correlation_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK ((assignee_kind IS NULL) = (assignee_id IS NULL))
);
CREATE INDEX IF NOT EXISTS idx_tasks_project_status ON tasks(project_id, status, created_at_ms, id);
CREATE INDEX IF NOT EXISTS idx_tasks_assignee ON tasks(assignee_kind, assignee_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_correlation ON tasks(correlation_id, id);

CREATE TABLE IF NOT EXISTS task_dependencies (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    depends_on_task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (task_id, depends_on_task_id),
    CHECK (task_id <> depends_on_task_id)
);
CREATE INDEX IF NOT EXISTS idx_task_dependencies_prerequisite
    ON task_dependencies(depends_on_task_id, task_id);

CREATE TABLE IF NOT EXISTS task_command_receipts (
    command_id TEXT PRIMARY KEY,
    request_hash TEXT NOT NULL,
    result_json TEXT NOT NULL,
    committed_seq INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL
);
"#;

const MIGRATION_V4: &str = r#"
CREATE TABLE IF NOT EXISTS task_execution_attempts (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    attempt_number INTEGER NOT NULL CHECK (attempt_number > 0),
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    lease_owner TEXT,
    lease_generation INTEGER NOT NULL DEFAULT 0 CHECK (lease_generation >= 0),
    lease_expires_at_ms INTEGER,
    checkpoint_json TEXT,
    checkpoint_revision INTEGER NOT NULL DEFAULT 0 CHECK (checkpoint_revision >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER,
    UNIQUE (task_id, attempt_number),
    CHECK (
        (status = 'running' AND lease_owner IS NOT NULL
            AND lease_expires_at_ms IS NOT NULL AND lease_generation > 0)
        OR
        (status <> 'running' AND lease_owner IS NULL AND lease_expires_at_ms IS NULL)
    ),
    CHECK (
        (status IN ('succeeded', 'failed') AND finished_at_ms IS NOT NULL)
        OR
        (status IN ('queued', 'running') AND finished_at_ms IS NULL)
    )
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_execution_active_task
    ON task_execution_attempts(task_id)
    WHERE status IN ('queued', 'running');
CREATE INDEX IF NOT EXISTS idx_execution_claim
    ON task_execution_attempts(status, lease_expires_at_ms, created_at_ms, id);
CREATE INDEX IF NOT EXISTS idx_execution_task_history
    ON task_execution_attempts(task_id, attempt_number);

CREATE TABLE IF NOT EXISTS execution_operation_receipts (
    operation_id TEXT PRIMARY KEY,
    request_hash TEXT NOT NULL,
    result_json TEXT NOT NULL,
    committed_seq INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL
);
"#;

const MIGRATION_V5: &str = r#"
CREATE TABLE IF NOT EXISTS providers (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    kind TEXT NOT NULL,
    base_url TEXT NOT NULL,
    default_model TEXT NOT NULL,
    api_key_secret TEXT,
    api_key_inline TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE provider_accounts (
    id TEXT PRIMARY KEY,
    provider_id TEXT NOT NULL,
    label TEXT NOT NULL,
    base_url TEXT NOT NULL,
    default_model_id TEXT NOT NULL,
    auth_method TEXT NOT NULL CHECK (auth_method IN ('none', 'credential_reference')),
    credential_ref TEXT,
    legacy_inline_credential TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);

INSERT INTO provider_accounts (
    id, provider_id, label, base_url, default_model_id, auth_method,
    credential_ref, legacy_inline_credential, enabled
)
SELECT
    id,
    kind,
    label,
    base_url,
    default_model,
    CASE
        WHEN NULLIF(trim(api_key_secret), '') IS NOT NULL
          OR NULLIF(trim(api_key_inline), '') IS NOT NULL
        THEN 'credential_reference'
        ELSE 'none'
    END,
    COALESCE(
        NULLIF(trim(api_key_secret), ''),
        CASE
            WHEN NULLIF(trim(api_key_inline), '') IS NOT NULL THEN 'provider:' || id
            ELSE NULL
        END
    ),
    NULLIF(trim(api_key_inline), ''),
    enabled
FROM providers;

DROP TABLE providers;
CREATE INDEX idx_provider_accounts_provider ON provider_accounts(provider_id, enabled);
"#;

const MIGRATION_V6: &str = r#"
CREATE TABLE IF NOT EXISTS artifacts (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL,
    owner_kind TEXT NOT NULL CHECK (owner_kind IN ('organization_member', 'agent')),
    title TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (
        kind IN ('code', 'document', 'presentation', 'image', 'video', 'audio',
                 'social_content', 'campaign', 'other')
    ),
    current_version INTEGER NOT NULL CHECK (current_version > 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_artifacts_project_updated
    ON artifacts(project_id, updated_at_ms DESC, id);

CREATE TABLE IF NOT EXISTS artifact_versions (
    artifact_id TEXT NOT NULL REFERENCES artifacts(id) ON DELETE CASCADE,
    version_number INTEGER NOT NULL CHECK (version_number > 0),
    storage_key TEXT NOT NULL,
    media_type TEXT NOT NULL,
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    provenance_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (artifact_id, version_number)
);

CREATE TABLE IF NOT EXISTS artifact_inputs (
    artifact_id TEXT NOT NULL,
    version_number INTEGER NOT NULL,
    input_artifact_id TEXT NOT NULL,
    input_version INTEGER NOT NULL,
    PRIMARY KEY (artifact_id, version_number, input_artifact_id, input_version),
    FOREIGN KEY (artifact_id, version_number)
        REFERENCES artifact_versions(artifact_id, version_number) ON DELETE CASCADE,
    FOREIGN KEY (input_artifact_id, input_version)
        REFERENCES artifact_versions(artifact_id, version_number)
);

CREATE INDEX IF NOT EXISTS idx_artifact_inputs_source
    ON artifact_inputs(input_artifact_id, input_version);
"#;

const MIGRATION_V7: &str = r#"
CREATE TABLE IF NOT EXISTS artifact_approvals (
    id TEXT PRIMARY KEY,
    artifact_id TEXT NOT NULL,
    version_number INTEGER NOT NULL,
    requester_id TEXT NOT NULL,
    requester_kind TEXT NOT NULL CHECK (requester_kind IN ('organization_member', 'agent')),
    requested_at_ms INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'rejected')),
    reviewer_id TEXT,
    decision_note TEXT,
    resolved_at_ms INTEGER,
    FOREIGN KEY (artifact_id, version_number)
        REFERENCES artifact_versions(artifact_id, version_number) ON DELETE CASCADE,
    CHECK (
        (status = 'pending' AND reviewer_id IS NULL AND decision_note IS NULL AND resolved_at_ms IS NULL)
        OR
        (status IN ('approved', 'rejected') AND reviewer_id IS NOT NULL AND resolved_at_ms IS NOT NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_artifact_approvals_one_request_per_version
    ON artifact_approvals(artifact_id, version_number);
CREATE INDEX IF NOT EXISTS idx_artifact_approvals_artifact_requested
    ON artifact_approvals(artifact_id, version_number, requested_at_ms, id);
"#;

const MIGRATION_V8: &str = r#"
ALTER TABLE tasks ADD COLUMN parent_task_id TEXT REFERENCES tasks(id) ON DELETE CASCADE;
CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_task_id, created_at_ms, id);
"#;

const MIGRATION_V9: &str = r#"
CREATE TABLE task_execution_attempts_v6 (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    attempt_number INTEGER NOT NULL CHECK (attempt_number > 0),
    status TEXT NOT NULL CHECK (status IN (
        'queued', 'running', 'awaiting_approval', 'awaiting_children',
        'succeeded', 'failed', 'cancelled'
    )),
    lease_owner TEXT,
    lease_generation INTEGER NOT NULL DEFAULT 0 CHECK (lease_generation >= 0),
    lease_expires_at_ms INTEGER,
    available_at_ms INTEGER NOT NULL,
    approval_request_id TEXT,
    checkpoint_json TEXT,
    checkpoint_revision INTEGER NOT NULL DEFAULT 0 CHECK (checkpoint_revision >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER,
    UNIQUE (task_id, attempt_number),
    CHECK (
        (status = 'running' AND lease_owner IS NOT NULL
            AND lease_expires_at_ms IS NOT NULL AND lease_generation > 0)
        OR
        (status <> 'running' AND lease_owner IS NULL AND lease_expires_at_ms IS NULL)
    ),
    CHECK (
        (status IN ('succeeded', 'failed', 'cancelled') AND finished_at_ms IS NOT NULL)
        OR
        (status IN ('queued', 'running', 'awaiting_approval', 'awaiting_children')
            AND finished_at_ms IS NULL)
    ),
    CHECK (
        (status = 'awaiting_approval' AND approval_request_id IS NOT NULL)
        OR status <> 'awaiting_approval'
    )
);
INSERT INTO task_execution_attempts_v6 (
    id, task_id, attempt_number, status, lease_owner, lease_generation,
    lease_expires_at_ms, available_at_ms, checkpoint_json, checkpoint_revision,
    created_at_ms, updated_at_ms, finished_at_ms
)
SELECT id, task_id, attempt_number, status, lease_owner, lease_generation,
       lease_expires_at_ms, created_at_ms, checkpoint_json, checkpoint_revision,
       created_at_ms, updated_at_ms, finished_at_ms
FROM task_execution_attempts;
DROP TABLE task_execution_attempts;
ALTER TABLE task_execution_attempts_v6 RENAME TO task_execution_attempts;
CREATE UNIQUE INDEX idx_execution_active_task
    ON task_execution_attempts(task_id)
    WHERE status IN ('queued', 'running', 'awaiting_approval', 'awaiting_children');
CREATE INDEX idx_execution_claim
    ON task_execution_attempts(status, available_at_ms, lease_expires_at_ms, created_at_ms, id);
CREATE INDEX idx_execution_task_history
    ON task_execution_attempts(task_id, attempt_number);
"#;

const MIGRATION_V10: &str = r#"
CREATE TABLE IF NOT EXISTS artifact_exports (
    id TEXT PRIMARY KEY,
    artifact_id TEXT NOT NULL,
    version_number INTEGER NOT NULL,
    format TEXT NOT NULL,
    file_name TEXT NOT NULL,
    media_type TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    exported_by TEXT NOT NULL,
    exported_at_ms INTEGER NOT NULL,
    FOREIGN KEY (artifact_id, version_number)
        REFERENCES artifact_versions(artifact_id, version_number) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_artifact_exports_artifact
    ON artifact_exports(artifact_id, exported_at_ms, id);
"#;

const MIGRATION_V11: &str = r#"
CREATE TABLE IF NOT EXISTS task_plans (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS task_deliverables (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
    spec_json TEXT NOT NULL,
    revises_task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    artifact_id TEXT REFERENCES artifacts(id) ON DELETE SET NULL,
    version_number INTEGER
);
"#;

const MIGRATION_V12: &str = r#"
CREATE TABLE IF NOT EXISTS automations (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL,
    trigger_json TEXT NOT NULL,
    plan_json TEXT NOT NULL,
    require_approval INTEGER NOT NULL,
    max_active_runs INTEGER NOT NULL,
    max_runs_per_day INTEGER NOT NULL,
    next_due_at_ms INTEGER,
    event_cursor INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_automations_project ON automations(project_id);
CREATE TABLE IF NOT EXISTS automation_runs (
    id TEXT PRIMARY KEY,
    automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    trigger_key TEXT NOT NULL,
    status TEXT NOT NULL,
    plan_task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    note TEXT,
    created_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER,
    UNIQUE (automation_id, trigger_key)
);
CREATE INDEX IF NOT EXISTS idx_automation_runs_plan ON automation_runs(plan_task_id);
"#;

const MIGRATION_V13: &str = r#"
CREATE TABLE IF NOT EXISTS crew_packages (
    digest TEXT PRIMARY KEY,
    publisher TEXT NOT NULL,
    slug TEXT NOT NULL,
    version TEXT NOT NULL,
    signed_json TEXT NOT NULL,
    added_at_ms INTEGER NOT NULL,
    UNIQUE (publisher, slug, version)
);
CREATE TABLE IF NOT EXISTS crew_installs (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    digest TEXT NOT NULL REFERENCES crew_packages(digest) ON DELETE CASCADE,
    installed_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, digest)
);
"#;

const MIGRATION_V14: &str = r#"
CREATE TABLE IF NOT EXISTS project_workspaces (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    kind TEXT,
    folder TEXT NOT NULL UNIQUE
);
"#;

const MIGRATION_V15: &str = r#"
CREATE TABLE IF NOT EXISTS workflow_schedules (
    workflow_id TEXT PRIMARY KEY,
    next_due_at_ms INTEGER NOT NULL
);
"#;

/// Keeps no link to the agent, so the count stays when a crew member is removed.
const MIGRATION_V16: &str = r#"
CREATE TABLE IF NOT EXISTS usage_requests (
    id INTEGER PRIMARY KEY,
    agent_id TEXT NOT NULL,
    agent_name TEXT NOT NULL,
    acp_flavor TEXT,
    provider_id TEXT NOT NULL,
    at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS usage_requests_at ON usage_requests(at_ms);
"#;

/// Migrations that need nothing beyond their SQL, in order.
const SQL_MIGRATIONS: &[(i32, &str)] = &[(10, MIGRATION_V10), (11, MIGRATION_V11), (12, MIGRATION_V12), (13, MIGRATION_V13), (14, MIGRATION_V14), (15, MIGRATION_V15), (16, MIGRATION_V16)];

pub fn migrate(conn: &mut Connection) -> Result<(), CoreError> {
    let mut version: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| CoreError::runtime(format!("Could not read database version: {e}"), false))?;

    if version > CURRENT_SCHEMA_VERSION {
        return Err(CoreError::lifecycle(format!(
            "Database schema version {version} is newer than this app supports ({CURRENT_SCHEMA_VERSION})."
        )));
    }

    if version < 1 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V1)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 1).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
        version = 1;
    }

    if version < 2 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        let has_event_schema_version: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pragma_table_info('domain_events') WHERE name = 'schema_version'
                )",
                [],
                |r| r.get(0),
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not inspect event schema: {e}"), false)
            })?;
        if !has_event_schema_version {
            tx.execute_batch(
                "ALTER TABLE domain_events ADD COLUMN schema_version INTEGER NOT NULL DEFAULT 1;",
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not version existing events: {e}"), false)
            })?;
        }
        tx.execute_batch(MIGRATION_V2)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 2).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    if version < 3 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V3)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 3).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
        version = 3;
    }

    if version < 4 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V4)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 4).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
        version = 4;
    }

    if version < 5 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V5)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 5).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
        version = 5;
    }

    if version < 6 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V6)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 6).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| CoreError::runtime(format!("Could not read database version: {e}"), false))?;
    if version < 7 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V7)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 7).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| CoreError::runtime(format!("Could not read database version: {e}"), false))?;
    if version < 8 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V8)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", 8).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| CoreError::runtime(format!("Could not read database version: {e}"), false))?;
    if version < 9 {
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(MIGRATION_V9)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        let has_approvals: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM sqlite_master
                    WHERE type = 'table' AND name = 'approvals'
                )",
                [],
                |row| row.get(0),
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not inspect approvals table: {e}"), false)
            })?;
        if has_approvals {
            for (column, definition) in [
                (
                    "execution_task_id",
                    "ALTER TABLE approvals ADD COLUMN execution_task_id TEXT REFERENCES tasks(id) ON DELETE CASCADE;",
                ),
                (
                    "execution_attempt_id",
                    "ALTER TABLE approvals ADD COLUMN execution_attempt_id TEXT REFERENCES task_execution_attempts(id) ON DELETE CASCADE;",
                ),
                ("arguments_hash", "ALTER TABLE approvals ADD COLUMN arguments_hash TEXT;"),
                ("consumed_at_ms", "ALTER TABLE approvals ADD COLUMN consumed_at_ms INTEGER;"),
            ] {
                let has_column: bool = tx
                    .query_row(
                        "SELECT EXISTS(
                            SELECT 1 FROM pragma_table_info('approvals') WHERE name = ?1
                        )",
                        [column],
                        |row| row.get(0),
                    )
                    .map_err(|e| {
                        CoreError::runtime(format!("Could not inspect approval column: {e}"), false)
                    })?;
                if !has_column {
                    tx.execute_batch(definition).map_err(|e| {
                        CoreError::runtime(format!("Could not migrate approval column: {e}"), false)
                    })?;
                }
            }
        }
        tx.pragma_update(None, "user_version", 9).map_err(|e| {
            CoreError::runtime(format!("Could not update schema version: {e}"), false)
        })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    for (target, sql) in SQL_MIGRATIONS {
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| {
                CoreError::runtime(format!("Could not read database version: {e}"), false)
            })?;
        if version >= *target {
            continue;
        }
        let tx = conn
            .transaction()
            .map_err(|e| CoreError::runtime(format!("Could not start migration: {e}"), false))?;
        tx.execute_batch(sql)
            .map_err(|e| CoreError::runtime(format!("Database migration failed: {e}"), false))?;
        tx.pragma_update(None, "user_version", target)
            .map_err(|e| {
                CoreError::runtime(format!("Could not update schema version: {e}"), false)
            })?;
        tx.commit()
            .map_err(|e| CoreError::runtime(format!("Could not commit migration: {e}"), false))?;
    }

    Ok(())
}

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
    data_dir: PathBuf,
}

impl Storage {
    pub fn open_in_memory() -> Result<Self, CoreError> {
        let mut conn = Connection::open_in_memory().map_err(|e| {
            CoreError::runtime(format!("Failed to open in-memory database: {e}"), false)
        })?;
        configure_connection(&conn)?;
        migrate(&mut conn)?;
        let data_dir = std::env::temp_dir().join(format!("nomibot-mem-{}", uuid::Uuid::new_v4()));
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            data_dir,
        })
    }

    pub fn open_at(data_dir: impl AsRef<Path>) -> Result<Self, CoreError> {
        let data_dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| CoreError::runtime(format!("Could not create data folder: {e}"), false))?;
        let db_path = data_dir.join("nomibot.db");
        let mut conn = Connection::open(&db_path)
            .map_err(|e| CoreError::runtime(format!("Could not open database: {e}"), false))?;
        configure_connection(&conn)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            data_dir,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn with_conn<R>(
        &self,
        f: impl FnOnce(&Connection) -> Result<R, CoreError>,
    ) -> Result<R, CoreError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::lifecycle("Database lock poisoned."))?;
        f(&guard)
    }

    pub fn with_conn_mut<R>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<R, CoreError>,
    ) -> Result<R, CoreError> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::lifecycle("Database lock poisoned."))?;
        f(&mut guard)
    }
}

fn configure_connection(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|e| CoreError::runtime(format!("Could not configure SQLite: {e}"), false))
}

/// Adds plain-language context to a SQLite failure.
pub(crate) fn db<T>(result: rusqlite::Result<T>, action: &str) -> Result<T, CoreError> {
    result.map_err(|error| CoreError::runtime(format!("Could not {action}: {error}"), false))
}
