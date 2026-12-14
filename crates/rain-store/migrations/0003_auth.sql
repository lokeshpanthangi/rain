-- 0003 (plan task W2): passwords and sign-in sessions.

-- One login per user. Kept apart from `users` so a user can exist without a
-- password (a future phone pairing or invite) and so password hashes are
-- never selected by accident with the rest of a user's row.
CREATE TABLE logins (
    user_id       TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    -- An Argon2id PHC string; the salt and settings travel inside it.
    password_hash TEXT NOT NULL,
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- A signed-in browser. Only a SHA-256 of the cookie's token is stored, so a
-- copy of the database does not let anyone sign in. A session ends after a
-- stretch with no use (see rain_store::auth::SESSION_IDLE_DAYS).
CREATE TABLE sessions (
    token_hash   TEXT PRIMARY KEY NOT NULL,
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- Sent back in every form and htmx request that changes something.
    csrf_token   TEXT NOT NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_seen_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE INDEX sessions_by_user ON sessions (user_id);
CREATE INDEX sessions_by_last_seen ON sessions (last_seen_at);
