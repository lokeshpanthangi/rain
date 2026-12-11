-- 0001: the first migration. Later tables (users, conversations, messages,
-- approvals, jobs, usage) arrive in their own numbered files, one per plan task.
-- Never edit a migration that has shipped; add a new one instead.

-- Small key/value settings owned by the server itself.
CREATE TABLE app_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
