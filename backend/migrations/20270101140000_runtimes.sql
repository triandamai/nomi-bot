CREATE TABLE worker_nodes (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    device_id text NOT NULL,
    name text NOT NULL,
    platform text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'online',
    capabilities_json text NOT NULL DEFAULT '[]',
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX worker_nodes_workspace ON worker_nodes (workspace_id, last_seen_at DESC);

CREATE TABLE execution_jobs (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    kind text NOT NULL,
    target_id text NOT NULL,
    agent_id text,
    prompt text NOT NULL DEFAULT '',
    payload_json text NOT NULL DEFAULT '{}',
    status text NOT NULL DEFAULT 'queued',
    lease_owner text,
    lease_generation bigint NOT NULL DEFAULT 0,
    lease_expires_at timestamptz,
    draft_text text,
    thinking_text text,
    error_message text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX execution_jobs_claim ON execution_jobs (workspace_id, status, lease_expires_at, created_at)
    WHERE status IN ('queued', 'running');
CREATE INDEX execution_jobs_target ON execution_jobs (workspace_id, target_id, created_at DESC);
