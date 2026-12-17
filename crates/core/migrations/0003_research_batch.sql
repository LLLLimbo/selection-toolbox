-- A WorkBuddy batch is scoped to one Seerfar session lock, including renewals.
ALTER TABLE session_locks ADD COLUMN research_claims INTEGER NOT NULL DEFAULT 0;
