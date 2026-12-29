CREATE TABLE agents (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    title text NOT NULL DEFAULT '',
    avatar_seed text NOT NULL DEFAULT '',
    accent_color text NOT NULL DEFAULT '',
    system_soul text NOT NULL DEFAULT '',
    runtime_kind text NOT NULL DEFAULT 'native',
    acp_flavor text,
    provider_id text NOT NULL DEFAULT 'ollama',
    model_id text NOT NULL DEFAULT '',
    permission_level text NOT NULL DEFAULT 'ask',
    pinned boolean NOT NULL DEFAULT false,
    uses_memory boolean NOT NULL DEFAULT true,
    enabled_tools text[] NOT NULL DEFAULT '{}',
    enabled_mcp_servers text[] NOT NULL DEFAULT '{}',
    phase text NOT NULL DEFAULT 'idle',
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX agents_workspace ON agents (workspace_id, id DESC) WHERE deleted_at IS NULL;
