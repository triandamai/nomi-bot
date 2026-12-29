CREATE TABLE channels (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    topic text NOT NULL DEFAULT '',
    owner_agent_id text,
    member_agent_ids text[] NOT NULL DEFAULT '{}',
    archived boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX channels_workspace ON channels (workspace_id, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE threads (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    agent_id text NOT NULL,
    title text NOT NULL DEFAULT '',
    is_main boolean NOT NULL DEFAULT false,
    parent_thread_id text,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX threads_workspace ON threads (workspace_id, agent_id, id DESC) WHERE deleted_at IS NULL;

-- Messages are in WITH_FILES so attachments point directly at a message row.
CREATE TABLE messages (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    conversation_id text NOT NULL,
    thread_id text NOT NULL,
    role text NOT NULL,
    sender_name text NOT NULL DEFAULT '',
    sender_agent_id text,
    text text NOT NULL DEFAULT '',
    blocks_json text NOT NULL DEFAULT '[]',
    attachment_file_ids text[] NOT NULL DEFAULT '{}',
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX messages_workspace ON messages (workspace_id, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX messages_conversation ON messages (workspace_id, conversation_id, thread_id, id ASC) WHERE deleted_at IS NULL;

CREATE TABLE approvals (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    agent_id text NOT NULL,
    conversation_id text NOT NULL,
    thread_id text NOT NULL,
    tool_name text NOT NULL,
    summary text NOT NULL DEFAULT '',
    target_path text,
    status text NOT NULL DEFAULT 'pending',
    decision text,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX approvals_workspace ON approvals (workspace_id, status, id DESC) WHERE deleted_at IS NULL;
