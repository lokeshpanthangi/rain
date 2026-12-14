//! The phone's one SQLite file and its schema.
//!
//! Migrations are numbered by `PRAGMA user_version`: each entry in
//! [`MIGRATIONS`] runs once, in order, inside a transaction. Never edit a
//! shipped migration; add a new one.

use rusqlite::Connection;

/// Each string is one schema version.
const MIGRATIONS: &[&str] = &[
    // 1: chats, memory, routines, usage, settings.
    "
    CREATE TABLE conversation (
        id          TEXT PRIMARY KEY,
        title       TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );
    CREATE INDEX conversation_by_update ON conversation (updated_at DESC);

    CREATE TABLE message (
        id              TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversation (id) ON DELETE CASCADE,
        role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
        text            TEXT NOT NULL,
        model           TEXT,
        created_at      INTEGER NOT NULL
    );
    CREATE INDEX message_by_conversation ON message (conversation_id);

    -- Memory notes. `n` is the stable integer key the search index needs.
    CREATE TABLE memory (
        n           INTEGER PRIMARY KEY,
        id          TEXT NOT NULL UNIQUE,
        text        TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );
    CREATE VIRTUAL TABLE memory_search USING fts5 (
        text, content = 'memory', content_rowid = 'n', tokenize = 'unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER memory_added AFTER INSERT ON memory BEGIN
        INSERT INTO memory_search (rowid, text) VALUES (new.n, new.text);
    END;
    CREATE TRIGGER memory_removed AFTER DELETE ON memory BEGIN
        INSERT INTO memory_search (memory_search, rowid, text) VALUES ('delete', old.n, old.text);
    END;
    CREATE TRIGGER memory_changed AFTER UPDATE OF text ON memory BEGIN
        INSERT INTO memory_search (memory_search, rowid, text) VALUES ('delete', old.n, old.text);
        INSERT INTO memory_search (rowid, text) VALUES (new.n, new.text);
    END;

    CREATE TABLE routine (
        id              TEXT PRIMARY KEY,
        title           TEXT NOT NULL,
        prompt          TEXT NOT NULL,
        every_minutes   INTEGER NOT NULL CHECK (every_minutes >= 15),
        enabled         INTEGER NOT NULL DEFAULT 1,
        conversation_id TEXT REFERENCES conversation (id) ON DELETE SET NULL,
        last_run_at     INTEGER,
        next_run_at     INTEGER NOT NULL,
        created_at      INTEGER NOT NULL
    );

    -- One row per model call. Cost is in millionths of a US dollar; NULL
    -- when the model has no known price.
    CREATE TABLE usage (
        id              INTEGER PRIMARY KEY,
        conversation_id TEXT REFERENCES conversation (id) ON DELETE SET NULL,
        provider        TEXT NOT NULL,
        model           TEXT NOT NULL,
        input           INTEGER NOT NULL,
        cached_input    INTEGER NOT NULL,
        cache_write     INTEGER NOT NULL,
        output          INTEGER NOT NULL,
        cost_micro_usd  INTEGER,
        created_at      INTEGER NOT NULL
    );
    CREATE INDEX usage_by_time ON usage (created_at);

    -- Non-secret preferences. API keys never go here.
    CREATE TABLE setting (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );
    ",
    // 2: remote MCP servers and sign-ins under way. Tokens never go here;
    // they live in the phone's secure store.
    "
    CREATE TABLE mcp_server (
        id          TEXT PRIMARY KEY,
        name        TEXT NOT NULL,
        url         TEXT NOT NULL,
        enabled     INTEGER NOT NULL DEFAULT 1,
        ask_first   INTEGER NOT NULL DEFAULT 1,
        tools_json  TEXT NOT NULL DEFAULT '[]',
        status      TEXT NOT NULL DEFAULT 'unchecked',
        created_at  INTEGER NOT NULL
    );

    -- A sign-in started in the browser, until its answer comes back (15 minutes).
    CREATE TABLE pending_sign_in (
        state           TEXT PRIMARY KEY,
        server_id       TEXT NOT NULL REFERENCES mcp_server (id) ON DELETE CASCADE,
        verifier        TEXT NOT NULL,
        client_id       TEXT NOT NULL,
        token_endpoint  TEXT NOT NULL,
        resource        TEXT NOT NULL,
        created_at      INTEGER NOT NULL
    );
    ",
    // 3: one-off reminders; the app shows them as notifications.
    "
    CREATE TABLE reminder (
        id          TEXT PRIMARY KEY,
        text        TEXT NOT NULL,
        due_at      INTEGER NOT NULL,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX reminder_by_due ON reminder (due_at);
    ",
];

/// Open (or create) the database at `path` and bring its schema up to date.
pub(crate) fn open(path: &str) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    // WAL keeps reads from waiting on writes; NORMAL sync is safe with WAL
    // and saves a flush per write, which matters on phone storage.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    Ok(())
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let current = usize::try_from(current).unwrap_or(0);
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// The schema version a fresh database ends at.
#[cfg(test)]
pub(crate) const LATEST: i64 = MIGRATIONS.len() as i64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_reaches_the_latest_version_and_reopens() {
        let dir = std::env::temp_dir().join(format!("rain-db-{}", ulid::Ulid::generate()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("rain.db");
        let path = path.to_str().expect("utf-8 path");

        let conn = open(path).expect("open");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("version");
        assert_eq!(version, LATEST);
        drop(conn);

        // Opening again runs nothing and keeps the version.
        let conn = open(path).expect("reopen");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("version");
        assert_eq!(version, LATEST);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
