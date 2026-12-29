-- What is known about files. Their bytes are in storage, under the id of the workspace and the file.
CREATE TABLE files (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    -- Only they may send the bytes.
    added_by uuid REFERENCES users ON DELETE SET NULL,
    owner_feature text NOT NULL,
    owner_id uuid NOT NULL,
    -- Empty once the bytes are gone from storage too.
    name text NOT NULL,
    type text NOT NULL,
    size bigint NOT NULL,
    ready boolean NOT NULL DEFAULT false,
    has_preview boolean NOT NULL DEFAULT false,
    -- Storage's name for the upload while it runs.
    upload text,
    version bigint NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX files_workspace ON files (workspace_id, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX files_owner ON files (owner_id);
CREATE INDEX files_unfinished ON files (created_at) WHERE NOT ready AND deleted_at IS NULL;
CREATE INDEX files_deleted ON files (deleted_at) WHERE name <> '';
