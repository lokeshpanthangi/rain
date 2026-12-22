//! The note at the end of the person's message: where they are and what
//! Mira knows about them, so the instructions never change and a provider's
//! prompt cache keeps hitting them.
//!
//! The first message of a chat (and the first after a summary, or on a new
//! day) carries the whole note. Later messages carry only what changed:
//! a note saved or forgotten, a new place, an older note the new words touch.
//! Each note is saved with its message and sent the same way every time, so
//! the history before the newest message never changes either.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::assist;
use crate::memory;

/// About 300 tokens of notes at most.
const NOTE_CHARS: usize = 1_200;
/// Plans this many days ahead show as coming up.
const AHEAD_DAYS: i64 = 60;
/// Plans that passed this many days ago still show.
const PASSED_DAYS: i64 = 7;
/// Notes kept in the state to diff against.
const STATE_NOTES: usize = 80;

/// Where the person is, as the note says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// The phone's location, as a town or city.
    Phone(String),
    /// No location: the home a memory note gives.
    Home(String),
    Unknown,
}

impl Place {
    fn key(&self) -> String {
        match self {
            Self::Phone(c) => format!("phone:{c}"),
            Self::Home(c) => format!("home:{c}"),
            Self::Unknown => String::new(),
        }
    }

    fn line(&self) -> String {
        match self {
            Self::Phone(c) => format!("Where they are: {c} (the phone's location)."),
            Self::Home(c) => {
                format!("Where they are: the phone gave no location; their home, from memory: {c}.")
            }
            Self::Unknown => {
                "Where they are: not known yet. Ride, food and ticket sites use the phone's \
                 location, so open them rather than ask; ask only when nothing else can tell."
                    .into()
            }
        }
    }
}

/// What the last note showed, kept on the chat to diff against.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct State {
    pub day: String,
    pub place: String,
    pub at: i64,
    /// The chat's summary point when this note was made: a new summary
    /// sums up the whole note, so the next message carries it again.
    pub upto: i64,
    /// Note id → (updated_at, its line).
    pub notes: BTreeMap<String, (i64, String)>,
}

impl State {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        let mut notes = BTreeMap::new();
        for n in v["notes"].as_array()? {
            notes.insert(
                n[0].as_str()?.to_owned(),
                (n[1].as_i64()?, n[2].as_str()?.to_owned()),
            );
        }
        Some(Self {
            day: v["day"].as_str()?.to_owned(),
            place: v["place"].as_str().unwrap_or("").to_owned(),
            at: v["at"].as_i64().unwrap_or(0),
            upto: v["upto"].as_i64().unwrap_or(0),
            notes,
        })
    }

    pub(crate) fn to_text(&self) -> String {
        let notes: Vec<Value> = self
            .notes
            .iter()
            .map(|(id, (at, line))| json!([id, at, line]))
            .collect();
        json!({"day": self.day, "place": self.place, "at": self.at, "upto": self.upto, "notes": notes}).to_string()
    }
}

/// One memory note as the context shows it.
#[derive(Debug, Clone)]
struct Pick {
    id: String,
    updated_at: i64,
    line: String,
}

/// The notes worth showing now: plans coming up and just passed, the newest
/// notes, and older ones the message's words touch. About [`NOTE_CHARS`].
fn pick(
    db: &Connection,
    words: &str,
    today: &str,
    clock: &assist::Clock,
) -> rusqlite::Result<(Vec<Pick>, Vec<Pick>)> {
    let mut stmt = db.prepare_cached(&format!(
        "{} ORDER BY updated_at DESC, n DESC",
        memory::NOTE_SELECT
    ))?;
    let notes = stmt
        .query_map([], memory::read_note)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let line = |n: &crate::MemoryNote| {
        let text = n.text.replace('\n', " ");
        let saved = clock.day(n.updated_at);
        match &n.day {
            Some(d) => format!("[{}] {}: {text}", n.tag, clock.date_line(d)),
            None => format!("[{}] {text} (saved {saved})", n.tag),
        }
    };
    let mut coming = Vec::new();
    let mut recent = Vec::new();
    for n in &notes {
        match n.day.as_deref().and_then(|d| days_between(today, d)) {
            Some(ahead) if (-PASSED_DAYS..=AHEAD_DAYS).contains(&ahead) => coming.push((ahead, n)),
            Some(_) => {}
            None => recent.push(n),
        }
    }
    coming.sort_by_key(|(ahead, n)| (*ahead, n.id.clone()));
    let mut out: Vec<Pick> = Vec::new();
    let mut used = 0;
    let mut add = |n: &crate::MemoryNote, out: &mut Vec<Pick>| -> bool {
        if out.iter().any(|p| p.id == n.id) {
            return true;
        }
        let l = line(n);
        if used + l.len() > NOTE_CHARS && !out.is_empty() {
            return false;
        }
        used += l.len();
        out.push(Pick {
            id: n.id.clone(),
            updated_at: n.updated_at,
            line: l,
        });
        true
    };
    // Matches first: they are why this message needs them.
    let mut matched = Vec::new();
    if let Some(fts) = crate::fts_query(&memory::search_words(words)) {
        let mut stmt = db.prepare_cached(
            "SELECT m.id FROM memory_search s JOIN memory m ON m.n = s.rowid
              WHERE memory_search MATCH ?1 ORDER BY bm25(memory_search) LIMIT 5",
        )?;
        let ids = stmt
            .query_map(params![fts], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            if let Some(n) = notes.iter().find(|n| n.id == id) {
                let mut one = Vec::new();
                if add(n, &mut one) {
                    matched.extend(one);
                }
            }
        }
    }
    for (_, n) in coming.iter().take(8) {
        if !add(n, &mut out) {
            break;
        }
    }
    for n in recent.iter().take(12) {
        if !add(n, &mut out) {
            break;
        }
    }
    matched.retain(|m| !out.iter().any(|o| o.id == m.id));
    Ok((out, matched))
}

fn days_between(a: &str, b: &str) -> Option<i64> {
    memory::days_between(a, b)
}

/// The chat's saved state, if any.
pub(crate) fn state(db: &Connection, conversation_id: &str) -> rusqlite::Result<Option<State>> {
    let text: Option<String> = db
        .query_row(
            "SELECT context_state FROM conversation WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(text.and_then(|t| State::parse(&t)))
}

pub(crate) fn save_state(
    db: &Connection,
    conversation_id: &str,
    state: Option<&State>,
) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE conversation SET context_state = ?2 WHERE id = ?1",
        params![
            conversation_id,
            state.map(State::to_text).unwrap_or_default()
        ],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// The note for a new message, and the state after it. `full` forces the
/// whole note (the first message after a summary).
pub(crate) fn note(
    db: &Connection,
    before: Option<&State>,
    words: &str,
    place: &Place,
    clock: &assist::Clock,
    at: i64,
    upto: i64,
    full: bool,
) -> rusqlite::Result<(String, State)> {
    let today = clock.day(at);
    let (shown, matched) = pick(db, words, &today, clock)?;
    let mut next = State {
        day: today.clone(),
        place: place.key(),
        at,
        upto,
        notes: before.map(|b| b.notes.clone()).unwrap_or_default(),
    };
    let whole = full || before.is_none_or(|b| b.day != today || b.upto != upto);
    let mut lines: Vec<String> = Vec::new();
    if whole {
        next.notes.clear();
        lines.push(place.line());
        if shown.is_empty() && matched.is_empty() {
            lines.push("What you know about them: nothing saved yet.".into());
        } else {
            lines.push(
                "What you know about them (saved notes; the [m…] tags are for the memory tool \
                 only, never write them in a reply):"
                    .into(),
            );
            for p in shown.iter().chain(matched.iter()) {
                lines.push(format!("- {}", p.line));
            }
        }
        for p in shown.iter().chain(matched.iter()) {
            next.notes
                .insert(p.id.clone(), (p.updated_at, p.line.clone()));
        }
    } else {
        let before = before.expect("checked above");
        if before.place != next.place {
            lines.push(match place {
                Place::Phone(c) => format!("Now in {c} (the phone's location)."),
                other => other.line(),
            });
        }
        // Saved or changed since the last note.
        let mut stmt = db.prepare_cached(&format!(
            "{} WHERE updated_at >= ?1 ORDER BY updated_at, n",
            memory::NOTE_SELECT
        ))?;
        let fresh = stmt
            .query_map(params![before.at], memory::read_note)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for n in fresh {
            let l = match &n.day {
                Some(d) => format!(
                    "[{}] {}: {}",
                    n.tag,
                    clock.date_line(d),
                    n.text.replace('\n', " ")
                ),
                None => format!(
                    "[{}] {} (saved {})",
                    n.tag,
                    n.text.replace('\n', " "),
                    clock.day(n.updated_at)
                ),
            };
            if before
                .notes
                .get(&n.id)
                .is_some_and(|(u, _)| *u == n.updated_at)
            {
                continue;
            }
            lines.push(format!("Saved: {l}"));
            next.notes.insert(n.id.clone(), (n.updated_at, l));
        }
        // Forgotten since: shown before, gone now.
        let ids: Vec<String> = before.notes.keys().cloned().collect();
        for id in ids {
            let still: bool = db
                .query_row(
                    "SELECT 1 FROM memory WHERE id = ?1",
                    params![id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !still && let Some((_, l)) = next.notes.remove(&id) {
                lines.push(format!("Forgotten: {}", strip_tag(&l)));
            }
        }
        // Older notes these words touch, not shown yet in this chat.
        for p in shown.iter().chain(matched.iter()) {
            if next.notes.contains_key(&p.id) {
                continue;
            }
            if matched.iter().any(|m| m.id == p.id) {
                lines.push(format!("May matter here: {}", p.line));
                next.notes
                    .insert(p.id.clone(), (p.updated_at, p.line.clone()));
            }
        }
    }
    while next.notes.len() > STATE_NOTES {
        let oldest = next
            .notes
            .iter()
            .min_by_key(|(_, (u, _))| *u)
            .map(|(id, _)| id.clone());
        match oldest {
            Some(id) => {
                next.notes.remove(&id);
            }
            None => break,
        }
    }
    let text = if lines.is_empty() {
        String::new()
    } else {
        format!(
            "[Context, from RAIN, not the person:\n{}]",
            lines.join("\n")
        )
    };
    Ok((text, next))
}

fn strip_tag(line: &str) -> &str {
    match line.strip_prefix('[').and_then(|l| l.split_once("] ")) {
        Some((_, rest)) => rest,
        None => line,
    }
}

/// The note for a chat's new message, saving the chat's state. `full`
/// forces the whole note.
pub(crate) fn for_chat(
    db: &Connection,
    conversation_id: &str,
    words: &str,
    place: &Place,
    clock: &assist::Clock,
    at: i64,
    full: bool,
) -> rusqlite::Result<String> {
    let upto: i64 = db
        .query_row(
            "SELECT summary_upto FROM conversation WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let before = state(db, conversation_id)?;
    let whole = full
        || before
            .as_ref()
            .is_none_or(|b| b.day != clock.day(at) || b.upto != upto);
    let since = before.as_ref().map_or(0, |b| b.at);
    let (text, next) = note(db, before.as_ref(), words, place, clock, at, upto, full)?;
    save_state(db, conversation_id, Some(&next))?;
    with_notebook(db, text, whole, since)
}

/// Mira's notebook (heartbeat.md) on the note: whole with a whole note,
/// and again when it changed since the chat's last message, so she carries
/// on from her wakes.
fn with_notebook(
    db: &Connection,
    text: String,
    whole: bool,
    since: i64,
) -> rusqlite::Result<String> {
    let get = |k: &str| -> rusqlite::Result<Option<String>> {
        db.query_row(
            "SELECT value FROM setting WHERE key = ?1",
            params![k],
            |r| r.get(0),
        )
        .optional()
    };
    let changed: i64 = get("heartbeat.notebook_at")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if !whole && changed < since {
        return Ok(text);
    }
    let entries = crate::notebook::parse(&get("heartbeat.notebook")?.unwrap_or_default());
    let open: Vec<String> = entries
        .iter()
        .filter(|e| !e.done)
        .map(|e| match &e.due {
            Some(d) => format!("- {}{} (due {d})", if e.todo { "[ ] " } else { "" }, e.text),
            None => format!("- {}{}", if e.todo { "[ ] " } else { "" }, e.text),
        })
        .collect();
    if open.is_empty() && whole {
        return Ok(text);
    }
    let book = if open.is_empty() {
        "Your notebook (heartbeat.md) is empty now.".to_owned()
    } else {
        format!(
            "Your notebook (heartbeat.md), what you noted on your own wakes; read it first and \
             carry on from it:\n{}",
            open.join("\n")
        )
    };
    Ok(match text.strip_suffix(']') {
        Some(body) => format!("{body}\n{book}]"),
        None => format!("[Context, from RAIN, not the person:\n{book}]"),
    })
}

/// Where they are: the phone's city when it is fresh, else the home a
/// memory note gives, else not known.
pub(crate) fn place(db: &Connection, phone: Option<String>) -> rusqlite::Result<Place> {
    if let Some(city) = phone.filter(|c| !c.trim().is_empty()) {
        return Ok(Place::Phone(city));
    }
    Ok(match home_from_memory(db)? {
        Some(home) => Place::Home(home),
        None => Place::Unknown,
    })
}

/// The town or city from a reverse search's answer.
pub(crate) fn city_of(body: &Value) -> Option<String> {
    let a = &body["address"];
    [
        "city",
        "town",
        "village",
        "city_district",
        "state_district",
        "county",
    ]
    .iter()
    .find_map(|k| a[*k].as_str())
    .map(str::to_owned)
    .filter(|c| !c.trim().is_empty())
}

/// A home from memory: a note that says where they live.
pub(crate) fn home_from_memory(db: &Connection) -> rusqlite::Result<Option<String>> {
    let mut stmt = db.prepare_cached(
        "SELECT m.text FROM memory_search s JOIN memory m ON m.n = s.rowid
          WHERE memory_search MATCH ?1 ORDER BY bm25(memory_search) LIMIT 5",
    )?;
    let found = stmt
        .query_map(
            params!["\"live\"* OR \"lives\" OR \"home\" OR \"based\" OR \"stay\" OR \"staying\""],
            |r| r.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found
        .into_iter()
        .find(|t| {
            let l = t.to_lowercase();
            [
                "live in",
                "lives in",
                "living in",
                "home is",
                "based in",
                "staying in",
                "stay in",
                "from ",
            ]
            .iter()
            .any(|w| l.contains(w))
        })
        .map(|t| t.replace('\n', " ").chars().take(120).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_goes_to_text_and_back() {
        let mut s = State {
            day: "2026-12-16".into(),
            place: "phone:Hyderabad".into(),
            at: 5,
            upto: 0,
            notes: BTreeMap::new(),
        };
        s.notes.insert("a".into(), (3, "[m1] likes tea".into()));
        assert_eq!(State::parse(&s.to_text()), Some(s));
        assert_eq!(State::parse("not json"), None);
    }

    #[test]
    fn the_notebook_rides_on_the_note_whole_and_when_it_changes() {
        let db = crate::db::open(":memory:").expect("db");
        let set = |k: &str, v: &str| {
            db.execute(
                "INSERT OR REPLACE INTO setting (key, value) VALUES (?1, ?2)",
                params![k, v],
            )
            .expect("set");
        };
        set(
            "heartbeat.notebook",
            "- [ ] Ask about the plumber (due 2026-12-16 10:00)\n- [x] Paid rent",
        );
        set("heartbeat.notebook_at", "100");
        let whole = with_notebook(
            &db,
            "[Context, from RAIN, not the person:\nx]".into(),
            true,
            0,
        )
        .expect("note");
        assert!(
            whole.contains("Ask about the plumber (due 2026-12-16 10:00)"),
            "{whole}"
        );
        assert!(!whole.contains("Paid rent"), "{whole}");
        assert!(whole.ends_with(']'));
        // Unchanged since the chat's last note: not repeated.
        assert_eq!(
            with_notebook(&db, String::new(), false, 200).expect("note"),
            ""
        );
        // Changed since: on the note again.
        let again = with_notebook(&db, String::new(), false, 50).expect("note");
        assert!(again.contains("plumber"), "{again}");
    }

    fn saved(db: &Connection, text: &str) -> String {
        memory::save(db, text, "note", None, memory::BY_CHAT)
            .expect("save")
            .id
    }

    #[test]
    fn the_first_note_is_whole_and_later_ones_say_only_what_changed() {
        let db = crate::db::open(":memory:").expect("db");
        let clock = assist::Clock::default();
        let cat = saved(&db, "My cat is Miso");
        let day = 1_797_000_000;
        let home = Place::Home("Hyderabad".into());
        let (first, state) = note(&db, None, "hi", &home, &clock, day, 0, false).expect("note");
        assert!(first.starts_with("[Context, from RAIN"), "{first}");
        assert!(
            first.contains("their home, from memory: Hyderabad"),
            "{first}"
        );
        assert!(first.contains("My cat is Miso"), "{first}");
        // Nothing changed: no note at all.
        let (same, state) =
            note(&db, Some(&state), "and?", &home, &clock, day + 60, 0, false).expect("note");
        assert_eq!(same, "");
        // A new place and a forgotten note, said once each.
        db.execute("DELETE FROM memory WHERE id = ?1", params![cat])
            .expect("forget");
        let phone = Place::Phone("Bengaluru".into());
        let (moved, state) =
            note(&db, Some(&state), "ok", &phone, &clock, day + 120, 0, false).expect("note");
        assert!(moved.contains("Now in Bengaluru"), "{moved}");
        assert!(moved.contains("Forgotten: My cat is Miso"), "{moved}");
        assert!(!moved.contains("What you know"), "{moved}");
        // A new day, or a new summary, brings the whole note back.
        let (next_day, _) = note(
            &db,
            Some(&state),
            "hi",
            &phone,
            &clock,
            day + 86_400,
            0,
            false,
        )
        .expect("note");
        assert!(next_day.contains("Where they are: Bengaluru"), "{next_day}");
        let (summed, _) =
            note(&db, Some(&state), "hi", &phone, &clock, day + 180, 7, false).expect("note");
        assert!(summed.contains("What you know about them"), "{summed}");
    }

    #[test]
    fn a_home_comes_from_memory_when_the_phone_gives_no_place() {
        let db = crate::db::open(":memory:").expect("db");
        assert_eq!(place(&db, None).expect("place"), Place::Unknown);
        saved(&db, "I live in Hyderabad, Gachibowli");
        assert!(
            matches!(place(&db, None).expect("place"), Place::Home(h) if h.contains("Hyderabad"))
        );
        assert_eq!(
            place(&db, Some("Chennai".into())).expect("place"),
            Place::Phone("Chennai".into())
        );
        let body = serde_json::json!({"address": {"suburb": "Gachibowli", "city": "Hyderabad"}});
        assert_eq!(city_of(&body).as_deref(), Some("Hyderabad"));
    }

    #[test]
    fn a_tag_comes_off_a_forgotten_line() {
        assert_eq!(
            strip_tag("[m4] likes tea (saved 2026-12-01)"),
            "likes tea (saved 2026-12-01)"
        );
        assert_eq!(strip_tag("plain"), "plain");
    }
}
