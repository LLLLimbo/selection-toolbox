CREATE TABLE workspace_owner (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    identity_hash TEXT NOT NULL CHECK (
        length(identity_hash) = 64 AND identity_hash NOT GLOB '*[^a-f0-9]*'
    )
);

-- Random local process identifiers, independent of any identity or token.
ALTER TABLE research_tasks ADD COLUMN desktop_run TEXT;
ALTER TABLE session_locks ADD COLUMN desktop_run TEXT;
