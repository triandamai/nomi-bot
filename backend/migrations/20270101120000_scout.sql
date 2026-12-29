CREATE TABLE follow_ups (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    agent_id text NOT NULL,
    thread_id text,
    topic text NOT NULL DEFAULT '',
    title text NOT NULL,
    detail text NOT NULL DEFAULT '',
    draft_reply text,
    status text NOT NULL DEFAULT 'open',
    pinned boolean NOT NULL DEFAULT false,
    due_at_ms bigint,
    snoozed_until_ms bigint,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX follow_ups_workspace ON follow_ups (workspace_id, status, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE routines (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    agent_id text NOT NULL,
    name text NOT NULL,
    prompt text NOT NULL DEFAULT '',
    trigger_kind text NOT NULL DEFAULT 'manual',
    schedule text NOT NULL DEFAULT '',
    check_script text,
    quiet_run boolean NOT NULL DEFAULT false,
    enabled boolean NOT NULL DEFAULT true,
    last_run_at_ms bigint,
    last_status text,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX routines_workspace ON routines (workspace_id, name);

CREATE TABLE workflows (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    revision bigint NOT NULL DEFAULT 1,
    graph_json text NOT NULL DEFAULT '{}',
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX workflows_workspace ON workflows (workspace_id, name);

CREATE TABLE automations (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    project_id text NOT NULL,
    name text NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    trigger_json text NOT NULL DEFAULT '{}',
    plan_json text NOT NULL DEFAULT '{}',
    require_approval boolean NOT NULL DEFAULT true,
    max_active_runs integer NOT NULL DEFAULT 1,
    max_runs_per_day integer NOT NULL DEFAULT 10,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX automations_workspace ON automations (workspace_id, project_id);

CREATE TABLE scout_configs (
    workspace_id uuid PRIMARY KEY REFERENCES workspaces ON DELETE CASCADE,
    enabled boolean NOT NULL DEFAULT true,
    daily_budget integer NOT NULL DEFAULT 20,
    quiet_start_hour integer NOT NULL DEFAULT 22,
    quiet_end_hour integer NOT NULL DEFAULT 8,
    updated_at timestamptz NOT NULL DEFAULT now()
);
