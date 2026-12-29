-- Google's own id for someone, which stays the same when their address changes.
CREATE TABLE google_accounts (
    google_id text PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX google_accounts_user ON google_accounts (user_id);
