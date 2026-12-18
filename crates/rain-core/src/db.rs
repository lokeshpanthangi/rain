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
    // 4: tasks, the day brief, and the built-in mail and calendar apps.
    "
    -- A to-do. `due_day` is the person's local day (YYYY-MM-DD); `due_at`
    -- is set too when it has a time. `source` says where it came from
    -- ('you', 'rain', 'mail', ...) and `source_ref` keeps one per mail.
    CREATE TABLE task (
        id          TEXT PRIMARY KEY,
        title       TEXT NOT NULL,
        notes       TEXT NOT NULL DEFAULT '',
        due_day     TEXT,
        due_at      INTEGER,
        done_at     INTEGER,
        source      TEXT NOT NULL DEFAULT 'you',
        source_ref  TEXT,
        link        TEXT,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );
    CREATE INDEX task_by_day ON task (done_at, due_day);

    -- Everything a source ever offered, so a to-do the person deleted
    -- doesn't come back with the next brief.
    CREATE TABLE source_seen (
        source      TEXT NOT NULL,
        source_ref  TEXT NOT NULL,
        seen_at     INTEGER NOT NULL,
        PRIMARY KEY (source, source_ref)
    );

    -- One row per day the brief was made: when, and what happened with mail.
    CREATE TABLE brief (
        day         TEXT PRIMARY KEY,
        made_at     INTEGER NOT NULL,
        note        TEXT NOT NULL DEFAULT ''
    );
    -- Events from connected calendars for a day, kept for the brief.
    CREATE TABLE brief_event (
        day         TEXT NOT NULL,
        key         TEXT NOT NULL,
        title       TEXT NOT NULL,
        starts_at   INTEGER,
        ends_at     INTEGER,
        all_day     INTEGER NOT NULL DEFAULT 0,
        source      TEXT NOT NULL,
        link        TEXT,
        PRIMARY KEY (day, key)
    );
    -- Ticks on things in a day's to-do that aren't tasks (events, reminders).
    CREATE TABLE brief_done (
        day         TEXT NOT NULL,
        key         TEXT NOT NULL,
        PRIMARY KEY (day, key)
    );

    -- The built-in apps (Google, Microsoft). Tokens live in the secure store.
    CREATE TABLE app_link (
        kind        TEXT PRIMARY KEY,
        account     TEXT NOT NULL DEFAULT '',
        status      TEXT NOT NULL DEFAULT 'unchecked',
        created_at  INTEGER NOT NULL
    );
    CREATE TABLE app_sign_in (
        state       TEXT PRIMARY KEY,
        kind        TEXT NOT NULL,
        verifier    TEXT NOT NULL,
        created_at  INTEGER NOT NULL
    );

    -- Messages RAIN sent on its own, and whether the person answered, so
    -- the model learns what's welcome.
    CREATE TABLE nudge (
        id              TEXT PRIMARY KEY,
        at              INTEGER NOT NULL,
        text            TEXT NOT NULL,
        why             TEXT NOT NULL DEFAULT '',
        conversation_id TEXT NOT NULL,
        replied_at      INTEGER
    );
    CREATE INDEX nudge_by_time ON nudge (at);
    ",
    // 5: money moving, read from bank and UPI text messages on the phone.
    "
    CREATE TABLE txn (
        key      TEXT PRIMARY KEY,
        at       INTEGER NOT NULL,
        amount   INTEGER NOT NULL,
        kind     TEXT NOT NULL,
        merchant TEXT NOT NULL DEFAULT '',
        account  TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL DEFAULT 'Other',
        sender   TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX txn_by_time ON txn (at);
    ",
    // 6: one thing arriving from several places is kept once, with each place.
    "
    ALTER TABLE task ADD COLUMN more_links TEXT NOT NULL DEFAULT '';
    ALTER TABLE txn ADD COLUMN also TEXT NOT NULL DEFAULT '';
    ",
    // 7: bills, renewals and dues read from texts and mail.
    "
    CREATE TABLE due_found (
        source_ref TEXT PRIMARY KEY,
        name       TEXT NOT NULL,
        kind       TEXT NOT NULL,
        amount     INTEGER,
        due_day    TEXT NOT NULL,
        source     TEXT NOT NULL,
        link       TEXT,
        found_at   INTEGER NOT NULL
    );
    CREATE INDEX due_found_by_day ON due_found (due_day);
    CREATE TABLE due_paid (
        key TEXT PRIMARY KEY,
        at  INTEGER NOT NULL
    );
    ",
    // 8: trains and flights read from booking texts and mail.
    "
    CREATE TABLE trip (
        key        TEXT PRIMARY KEY,
        mode       TEXT NOT NULL,
        pnr        TEXT NOT NULL,
        number     TEXT NOT NULL,
        origin     TEXT NOT NULL,
        dest       TEXT NOT NULL,
        day        TEXT NOT NULL,
        departs_at INTEGER,
        arrives_at INTEGER,
        seats      TEXT NOT NULL DEFAULT '',
        class      TEXT NOT NULL DEFAULT '',
        ticket     TEXT NOT NULL DEFAULT '',
        source     TEXT NOT NULL,
        source_ref TEXT NOT NULL,
        link       TEXT,
        status     TEXT,
        gate       TEXT,
        live_at    INTEGER,
        found_at   INTEGER NOT NULL
    );
    CREATE INDEX trip_by_day ON trip (day);
    ",
    // 9: files and photos attached to messages. The files stay in the app's storage.
    "
    CREATE TABLE attachment (
        message_id TEXT NOT NULL REFERENCES message(id) ON DELETE CASCADE,
        n          INTEGER NOT NULL,
        name       TEXT NOT NULL,
        mime       TEXT NOT NULL,
        path       TEXT NOT NULL,
        text       TEXT,
        PRIMARY KEY (message_id, n)
    );
    ",
    // 10: the tools a reply used, so later turns remember what was done.
    "
    ALTER TABLE message ADD COLUMN tools TEXT;
    ",
    // 11: routines at set times, on some days, or between two times.
    "
    ALTER TABLE routine ADD COLUMN times TEXT;
    ALTER TABLE routine ADD COLUMN days TEXT;
    ALTER TABLE routine ADD COLUMN window_from INTEGER;
    ALTER TABLE routine ADD COLUMN window_to INTEGER;
    ",
    // 12: a colour per space, for its messages.
    "ALTER TABLE conversation ADD COLUMN color TEXT;",
    // 13: places. The kind of place a to-do needs, places the person saved,
    // the places the phone watches for each to-do, and the day each was nudged.
    "
    CREATE TABLE task_place (
        task_id TEXT PRIMARY KEY REFERENCES task (id) ON DELETE CASCADE,
        place   TEXT NOT NULL
    );
    CREATE TABLE saved_place (
        name    TEXT PRIMARY KEY COLLATE NOCASE,
        lat     REAL NOT NULL,
        lon     REAL NOT NULL,
        address TEXT NOT NULL DEFAULT ''
    );
    CREATE TABLE place_fence (
        id         TEXT PRIMARY KEY,
        task_id    TEXT NOT NULL REFERENCES task (id) ON DELETE CASCADE,
        place_name TEXT NOT NULL,
        lat        REAL NOT NULL,
        lon        REAL NOT NULL,
        near_lat   REAL NOT NULL,
        near_lon   REAL NOT NULL,
        found_at   INTEGER NOT NULL
    );
    CREATE INDEX place_fence_by_task ON place_fence (task_id);
    CREATE TABLE place_nudge (
        task_id TEXT PRIMARY KEY REFERENCES task (id) ON DELETE CASCADE,
        day     TEXT NOT NULL
    );
    ",
    // 14: a long chat keeps a short summary of its older messages, so the
    // model reads that plus the newest messages instead of a sliding window.
    // `summary_upto` is the rowid of the last message the summary covers.
    "
    ALTER TABLE conversation ADD COLUMN summary TEXT NOT NULL DEFAULT '';
    ALTER TABLE conversation ADD COLUMN summary_upto INTEGER NOT NULL DEFAULT 0;
    ",
    // 15: memory notes get a kind and the day they are about, so plans stay
    // in view until they pass; every change is logged so it can be undone.
    // A reply keeps the notes it saved, for the "Remembered" line under it.
    "
    ALTER TABLE memory ADD COLUMN kind TEXT NOT NULL DEFAULT 'note';
    ALTER TABLE memory ADD COLUMN day TEXT;
    ALTER TABLE memory ADD COLUMN source TEXT NOT NULL DEFAULT 'you';
    CREATE TABLE memory_change (
        n          INTEGER PRIMARY KEY,
        memory_id  TEXT NOT NULL,
        action     TEXT NOT NULL,
        before     TEXT,
        after      TEXT,
        by         TEXT NOT NULL,
        at         INTEGER NOT NULL,
        undone     INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX memory_change_by_time ON memory_change (at);
    ALTER TABLE message ADD COLUMN remembered TEXT;
    ",
    // 16: background jobs. A job keeps its own turns after every step, so it
    // can stop and start again, even after the app was closed.
    "
    CREATE TABLE job (
        id              TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversation (id) ON DELETE CASCADE,
        goal            TEXT NOT NULL,
        brief           TEXT NOT NULL,
        status          TEXT NOT NULL,
        step            TEXT NOT NULL DEFAULT '',
        rounds          INTEGER NOT NULL DEFAULT 0,
        turns           TEXT,
        result          TEXT,
        made            TEXT NOT NULL DEFAULT '[]',
        reported        INTEGER NOT NULL DEFAULT 0,
        inbox           TEXT NOT NULL DEFAULT '',
        created_at      INTEGER NOT NULL,
        updated_at      INTEGER NOT NULL
    );
    CREATE INDEX job_by_conversation ON job (conversation_id);
    ",
    // 17: links a chat really saw (typed by the person, found by a search,
    // read on a page or from a connection), so a later reply can open them
    // again. And what a background job did with its tools, for its report.
    "
    ALTER TABLE job ADD COLUMN ran TEXT NOT NULL DEFAULT '';
    CREATE TABLE link_seen (
        conversation_id TEXT NOT NULL REFERENCES conversation (id) ON DELETE CASCADE,
        url             TEXT NOT NULL,
        at              INTEGER NOT NULL,
        PRIMARY KEY (conversation_id, url)
    );
    ",
    // 18: the note of date, place and memory each message carries (so the
    // instructions never change and the prompt cache keeps hitting), what a
    // chat was last told, and reminders that repeat until the person is done.
    "
    ALTER TABLE message ADD COLUMN context TEXT;
    ALTER TABLE conversation ADD COLUMN context_state TEXT NOT NULL DEFAULT '';
    ALTER TABLE reminder ADD COLUMN repeat_minutes INTEGER;
    ALTER TABLE reminder ADD COLUMN repeat_until INTEGER;
    ALTER TABLE reminder ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE routine ADD COLUMN starts_at INTEGER;
    ALTER TABLE routine ADD COLUMN ends_at INTEGER;
    ALTER TABLE routine ADD COLUMN runs_left INTEGER;
    ALTER TABLE routine ADD COLUMN stop_when TEXT;
    ALTER TABLE routine ADD COLUMN span TEXT;
    ALTER TABLE routine ADD COLUMN ended INTEGER NOT NULL DEFAULT 0;
    ",
    // 19: a routine is a notify one (its line goes out as it is, no model
    // call) or an agent one (Mira does the work); NULL, for routines made
    // before, is decided from the prompt. A run's note to Mira is kept in
    // the chat for her but never shown, and older runs' prompts go hidden too.
    "
    ALTER TABLE routine ADD COLUMN kind TEXT;
    ALTER TABLE message ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
    UPDATE message SET hidden = 1
     WHERE role = 'user'
       AND EXISTS (SELECT 1 FROM routine r
                    WHERE r.conversation_id = message.conversation_id
                      AND trim(r.prompt) = trim(message.text));
    ",
    // Mira wakes on her own: before an event, at meals, the evening before
    // a trip, for a reminder and on a heartbeat. Each reason wakes her once.
    "
    ALTER TABLE nudge ADD COLUMN kind TEXT NOT NULL DEFAULT 'check-in';
    CREATE TABLE wake_log (
        key TEXT PRIMARY KEY,
        at  INTEGER NOT NULL
    );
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

    /// A phone on 1.0.5 or 1.0.6 kept each routine run's prompt as the
    /// person's own message. Moving up hides those, leaves the rest alone,
    /// and sorts each routine into a kind from what it asks.
    #[test]
    fn older_routine_runs_go_hidden_and_routines_get_a_kind() {
        let dir = std::env::temp_dir().join(format!("rain-db-{}", ulid::Ulid::generate()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("rain.db");
        let path = path.to_str().expect("utf-8 path");
        {
            let mut conn = Connection::open(path).expect("open");
            configure(&conn).expect("configure");
            for sql in &MIGRATIONS[..18] {
                let tx = conn.transaction().expect("tx");
                tx.execute_batch(sql).expect("migration");
                tx.commit().expect("commit");
            }
            conn.pragma_update(None, "user_version", 18)
                .expect("version");
            conn.execute_batch(
                "INSERT INTO conversation (id, title, created_at, updated_at)
                      VALUES ('walk', 'Stop walking', 1, 1), ('dad', 'Wish Dad', 1, 1),
                             ('main', 'Everything', 1, 1);
                 INSERT INTO routine (id, title, prompt, every_minutes, conversation_id, next_run_at, created_at)
                      VALUES ('r1', 'Stop walking', 'Stop walking, if you''re still out', 15, 'walk', 9, 1),
                             ('r2', 'Wish Dad', 'Only if today is Thursday 17 December 2026: wish Dad. On any other date, do nothing and answer with nothing.', 1440, 'dad', 9, 1);
                 INSERT INTO message (id, conversation_id, role, text, created_at) VALUES
                      ('m1', 'walk', 'user', 'Stop walking, if you''re still out', 2),
                      ('m2', 'walk', 'assistant', 'I''ve paused the routine.', 3),
                      ('m3', 'walk', 'user', 'why did you pause it?', 4),
                      ('m4', 'dad', 'user', 'Only if today is Thursday 17 December 2026: wish Dad. On any other date, do nothing and answer with nothing.', 5),
                      ('m5', 'main', 'user', 'Stop walking, if you''re still out', 6);",
            )
            .expect("old rows");
        }
        let conn = open(path).expect("move up");
        let hidden: Vec<String> = conn
            .prepare("SELECT id FROM message WHERE hidden = 1 ORDER BY id")
            .expect("query")
            .query_map([], |r| r.get(0))
            .expect("rows")
            .collect::<rusqlite::Result<_>>()
            .expect("ids");
        // Only the runs: the person's own question stays, and the same words
        // typed in another chat stay theirs.
        assert_eq!(hidden, ["m1", "m4"]);
        let kinds: Vec<Option<String>> = conn
            .prepare("SELECT kind FROM routine ORDER BY id")
            .expect("query")
            .query_map([], |r| r.get(0))
            .expect("rows")
            .collect::<rusqlite::Result<_>>()
            .expect("kinds");
        assert_eq!(kinds, [None, None], "the kind is worked out when read");
        drop(conn);
        let core = crate::RainCore::open(path.to_owned()).expect("core");
        let routines = core.routines().expect("routines");
        assert_eq!(routines[0].kind, crate::RoutineKind::Notify);
        assert_eq!(routines[1].kind, crate::RoutineKind::Agent);
        let walk = core.messages("walk".into()).expect("messages");
        assert_eq!(walk.len(), 2, "{walk:?}");
        assert!(
            walk.iter()
                .all(|m| m.text != "Stop walking, if you're still out")
        );
        assert!(core.messages("dad".into()).expect("messages").is_empty());
        // Routine chats leave the chat list; the main chat stays.
        let list: Vec<String> = core
            .list_conversations()
            .expect("list")
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(list, ["main"]);
        drop(core);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
