-- Curriculum skill map schema.
-- Each catalog_version is an immutable-ish row (published versions are never
-- updated; a new row is inserted for the next derived version).

CREATE TABLE IF NOT EXISTS catalog_versions (
    id           TEXT PRIMARY KEY,
    label        TEXT NOT NULL UNIQUE,
    status       TEXT NOT NULL CHECK (status IN ('Draft', 'Published')),
    derived_from TEXT REFERENCES catalog_versions(id),
    created_at   TEXT NOT NULL,
    data         JSONB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_catalog_versions_status ON catalog_versions(status);
