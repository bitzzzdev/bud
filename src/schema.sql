CREATE TABLE IF NOT EXISTS sessions (
    token_hash text PRIMARY KEY,
    expires timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS login_attempts (
    attempted_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE IF NOT EXISTS runs (
    id text PRIMARY KEY,
    status text NOT NULL,
    provider text NOT NULL,
    model text NOT NULL,
    prompt text NOT NULL,
    task jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS runs_status_created ON runs(status, created_at);
CREATE TABLE IF NOT EXISTS events (
    id bigserial PRIMARY KEY,
    run_id text NOT NULL REFERENCES runs(id),
    kind text NOT NULL,
    body text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS events_run_id ON events(run_id, id);
