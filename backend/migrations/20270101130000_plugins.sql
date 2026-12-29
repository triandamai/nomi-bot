-- Provider accounts store metadata and credential references only; secrets stay on devices/workers.
CREATE TABLE provider_accounts (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    label text NOT NULL,
    kind text NOT NULL,
    base_url text NOT NULL DEFAULT '',
    default_model text NOT NULL DEFAULT '',
    credential_ref text,
    enabled boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX provider_accounts_workspace ON provider_accounts (workspace_id, label);

CREATE TABLE mcp_servers (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    transport text NOT NULL DEFAULT 'http',
    url text,
    command text,
    args text[] NOT NULL DEFAULT '{}',
    enabled boolean NOT NULL DEFAULT true,
    discovered_tools integer NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX mcp_servers_workspace ON mcp_servers (workspace_id, name);

CREATE TABLE custom_tools (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    manifest_json text NOT NULL DEFAULT '{}',
    enabled boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, name)
);

CREATE TABLE skills (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    slug text NOT NULL,
    agent_id text,
    source_root text NOT NULL DEFAULT 'workspace',
    skill_md text NOT NULL DEFAULT '',
    sha256 text NOT NULL DEFAULT '',
    enabled boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX skills_workspace ON skills (workspace_id, slug);

CREATE TABLE memories (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    content text NOT NULL DEFAULT '',
    kind text NOT NULL DEFAULT 'fact',
    scope text NOT NULL DEFAULT 'workspace',
    scope_id text,
    pinned boolean NOT NULL DEFAULT false,
    archived boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX memories_workspace ON memories (workspace_id, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE crew_packages (
    digest text NOT NULL,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    publisher text NOT NULL,
    slug text NOT NULL,
    name text NOT NULL,
    version text NOT NULL,
    description text NOT NULL DEFAULT '',
    signed_json text NOT NULL,
    added_at_ms bigint NOT NULL,
    PRIMARY KEY (workspace_id, digest)
);

CREATE TABLE crew_package_installs (
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    digest text NOT NULL,
    project_id text NOT NULL,
    installed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, digest, project_id)
);
