//! Memory that keeps what the person says and uses it.
//!
//! Each note has a kind (about them, a person, a place, a plan, a like, a
//! habit) and, for plans and events, the day it is about. The instructions
//! show the plans coming up first, so a new chat about buses knows about
//! the move on the 30th, then the other notes, newest first. Notes the
//! instructions leave out but the new message touches ride on that message.
//!
//! Every change, by the person, the chat or RAINMO, is logged with what was
//! there before, so it can be undone from the Memory screen.

use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::{MemoryNote, RainCore, RainError, assist, found, new_id, not_blank, now, same};

/// What a note can be about. Anything else is a plain note.
pub(crate) const KINDS: &[&str] = &["about", "person", "place", "plan", "like", "habit", "note"];
/// Notes in the instructions besides plans, newest first, and the most text they take.
const NOTES_SHOWN: usize = 40;
const NOTES_CHARS: usize = 6_000;
/// Plans that passed stay in view this many days, then only search finds them.
const PASSED_DAYS: i64 = 14;
/// The longest note kept.
pub(crate) const NOTE_MAX: usize = 300;

/// Who made a change.
pub(crate) const BY_YOU: &str = "you";
pub(crate) const BY_CHAT: &str = "chat";
pub(crate) const BY_RAINMO: &str = "rainmo";

/// One change to memory, newest first on the Memory screen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MemoryChange {
    pub n: i64,
    pub memory_id: String,
    /// "added", "changed" or "forgot".
    pub action: String,
    /// The note's words before and after, where there were any.
    pub before: Option<String>,
    pub after: Option<String>,
    /// "you", "chat" or "rainmo".
    pub by: String,
    pub at: i64,
    pub undone: bool,
}

/// A note a reply saved, for the "Remembered" line under it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Remembered {
    pub id: String,
    pub text: String,
}

pub(crate) const NOTE_SELECT: &str =
    "SELECT id, text, created_at, updated_at, kind, day, source, n FROM memory";

pub(crate) fn read_note(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryNote> {
    Ok(MemoryNote {
        id: r.get(0)?,
        text: r.get(1)?,
        created_at: r.get(2)?,
        updated_at: r.get(3)?,
        kind: r.get(4)?,
        day: r.get(5)?,
        source: r.get(6)?,
        tag: format!("m{}", r.get::<_, i64>(7)?),
    })
}

/// A known kind, or "note".
pub(crate) fn kind_of(kind: Option<&str>) -> String {
    let k = kind.unwrap_or("").trim().to_lowercase();
    if KINDS.contains(&k.as_str()) {
        k
    } else {
        "note".into()
    }
}

/// A day written as YYYY-MM-DD, or none.
pub(crate) fn day_of(day: Option<&str>) -> Option<String> {
    let d = day?.trim();
    crate::dates::parse_day(d).map(|ymd| ymd.day())
}

/// What a note was, to log and to undo.
fn snapshot(db: &Connection, id: &str) -> rusqlite::Result<Option<Value>> {
    db.query_row(
        "SELECT text, kind, day, source, created_at FROM memory WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "text": r.get::<_, String>(0)?,
                "kind": r.get::<_, String>(1)?,
                "day": r.get::<_, Option<String>>(2)?,
                "source": r.get::<_, String>(3)?,
                "created_at": r.get::<_, i64>(4)?,
            }))
        },
    )
    .optional()
}

fn log(
    db: &Connection,
    id: &str,
    action: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    by: &str,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO memory_change (memory_id, action, before, after, by, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            action,
            before.map(Value::to_string),
            after.map(Value::to_string),
            by,
            now()
        ],
    )?;
    Ok(())
}

/// The words that say what a note is about, without numbers and months,
/// so "Moving to Bangalore on 30 Dec" and "... on 31 Dec" are one note.
fn gist(text: &str) -> BTreeSet<String> {
    const MONTHS: &[&str] = &[
        "jan",
        "feb",
        "mar",
        "apr",
        "may",
        "jun",
        "jul",
        "aug",
        "sep",
        "sept",
        "oct",
        "nov",
        "dec",
        "january",
        "february",
        "march",
        "april",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "now",
        "actually",
        "also",
        "still",
    ];
    same::words(text)
        .into_iter()
        .filter(|w| !w.chars().all(|c| c.is_ascii_digit()) && !MONTHS.contains(&w.as_str()))
        .collect()
}

/// Whether two notes say the same thing, maybe with a detail changed.
pub(crate) fn near(a: &str, b: &str) -> bool {
    let (wa, wb) = (gist(a), gist(b));
    let shared = wa.intersection(&wb).count();
    let all = wa.union(&wb).count();
    all > 0 && shared >= 2 && shared * 10 >= all * 6
}

/// The active note `text` repeats or corrects, if any.
pub(crate) fn twin(
    db: &Connection,
    text: &str,
    kind: &str,
) -> rusqlite::Result<Option<(String, String)>> {
    let mut stmt =
        db.prepare_cached("SELECT id, text, kind FROM memory ORDER BY updated_at DESC LIMIT 400")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, old, old_kind) = row?;
        let kinds_fit = old_kind == kind || old_kind == "note" || kind == "note";
        if kinds_fit && near(&old, text) {
            return Ok(Some((id, old)));
        }
    }
    Ok(None)
}

/// What a save did.
pub(crate) struct Saved {
    pub id: String,
    pub text: String,
    /// It changed a note that was already there.
    pub updated: bool,
    /// The same note was already there, word for word.
    pub unchanged: bool,
}

/// Save a note, or change the one it repeats or corrects.
pub(crate) fn save(
    db: &Connection,
    text: &str,
    kind: &str,
    day: Option<&str>,
    by: &str,
) -> rusqlite::Result<Saved> {
    let text: String = text.trim().chars().take(NOTE_MAX).collect();
    if let Some((id, old)) = twin(db, &text, kind)? {
        if old.trim().eq_ignore_ascii_case(text.trim()) {
            return Ok(Saved {
                id,
                text,
                updated: false,
                unchanged: true,
            });
        }
        change(db, &id, &text, Some(kind), Some(day), by)?;
        return Ok(Saved {
            id,
            text,
            updated: true,
            unchanged: false,
        });
    }
    let id = new_id();
    let at = now();
    db.execute(
        "INSERT INTO memory (id, text, created_at, updated_at, kind, day, source)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6)",
        params![id, text, at, kind, day, by],
    )?;
    let after = snapshot(db, &id)?;
    log(db, &id, "added", None, after.as_ref(), by)?;
    Ok(Saved {
        id,
        text,
        updated: false,
        unchanged: false,
    })
}

/// Change a note's words and, when given, its kind and day.
pub(crate) fn change(
    db: &Connection,
    id: &str,
    text: &str,
    kind: Option<&str>,
    day: Option<Option<&str>>,
    by: &str,
) -> rusqlite::Result<usize> {
    let before = snapshot(db, id)?;
    let Some(before) = before else {
        return Ok(0);
    };
    let kind = kind
        .map(str::to_owned)
        .unwrap_or_else(|| before["kind"].as_str().unwrap_or("note").to_owned());
    let day = match day {
        Some(d) => d.map(str::to_owned),
        None => before["day"].as_str().map(str::to_owned),
    };
    let text: String = text.trim().chars().take(NOTE_MAX).collect();
    let changed = db.execute(
        "UPDATE memory SET text = ?2, kind = ?3, day = ?4, updated_at = ?5 WHERE id = ?1",
        params![id, text, kind, day, now()],
    )?;
    let after = snapshot(db, id)?;
    log(db, id, "changed", Some(&before), after.as_ref(), by)?;
    Ok(changed)
}

/// Forget a note; the log keeps it for undo.
pub(crate) fn forget(db: &Connection, id: &str, by: &str) -> rusqlite::Result<usize> {
    let before = snapshot(db, id)?;
    let gone = db.execute("DELETE FROM memory WHERE id = ?1", params![id])?;
    if gone > 0 {
        log(db, id, "forgot", before.as_ref(), None, by)?;
    }
    Ok(gone)
}

/// The note a tag like "m12" (or "12") names.
pub(crate) fn by_tag(db: &Connection, tag: &str) -> rusqlite::Result<Option<(String, String)>> {
    let t = tag.trim().trim_start_matches('[').trim_end_matches(']');
    let n = t.trim_start_matches(['m', 'M']).parse::<i64>().ok();
    match n {
        Some(n) => db
            .query_row(
                "SELECT id, text FROM memory WHERE n = ?1",
                params![n],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional(),
        None => db
            .query_row(
                "SELECT id, text FROM memory WHERE id = ?1",
                params![t],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional(),
    }
}

/// Days between two YYYY-MM-DD days, `b` minus `a`.
fn days_between(a: &str, b: &str) -> Option<i64> {
    let (a, b) = (crate::dates::parse_day(a)?, crate::dates::parse_day(b)?);
    Some(crate::dates::ordinal(b) - crate::dates::ordinal(a))
}

/// Notes as the instructions show them: plans coming up first, then the
/// rest, newest first. `today` is the person's local day.
pub(crate) fn prompt_block(
    db: &Connection,
    today: &str,
    clock: &assist::Clock,
) -> rusqlite::Result<String> {
    let mut stmt = db.prepare_cached(&format!("{NOTE_SELECT} ORDER BY updated_at DESC, n DESC"))?;
    let notes = stmt
        .query_map([], read_note)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if notes.is_empty() {
        return Ok(String::new());
    }
    let mut coming: Vec<&MemoryNote> = Vec::new();
    let mut passed: Vec<&MemoryNote> = Vec::new();
    let mut rest: Vec<&MemoryNote> = Vec::new();
    for note in &notes {
        match note.day.as_deref().and_then(|d| days_between(today, d)) {
            Some(ahead) if ahead >= 0 => coming.push(note),
            Some(ahead) if ahead >= -PASSED_DAYS => passed.push(note),
            Some(_) if note.kind == "plan" => {}
            _ => rest.push(note),
        }
    }
    coming.sort_by(|a, b| a.day.cmp(&b.day));
    let line = |n: &MemoryNote| {
        let text = n.text.replace('\n', " ");
        match &n.day {
            Some(d) => format!("\n- [{}] {}: {}", n.tag, clock.date_line(d), text),
            None if n.kind != "note" => format!("\n- [{}] ({}) {}", n.tag, n.kind, text),
            None => format!("\n- [{}] {}", n.tag, text),
        }
    };
    let mut out = String::from(
        "\n\n# What you know about this person\nFrom what they told you. The [m…] tags are for \
         update_memory and forget only; never write them in a reply.",
    );
    if !coming.is_empty() {
        out.push_str("\n\nComing up:");
        for n in coming.iter().take(30) {
            out.push_str(&line(n));
        }
    }
    if !passed.is_empty() {
        out.push_str("\n\nPassed lately:");
        for n in passed.iter().take(10) {
            out.push_str(&line(n));
        }
    }
    if !rest.is_empty() {
        out.push_str("\n\nNotes:");
        let mut used = 0;
        for n in rest.iter().take(NOTES_SHOWN) {
            used += n.text.len();
            if used > NOTES_CHARS {
                break;
            }
            out.push_str(&line(n));
        }
    }
    Ok(out)
}

/// Words that point at travel, so "buses" finds the move and the trip.
const TRAVEL: &[&str] = &[
    "bus", "buses", "train", "trains", "flight", "flights", "ticket", "tickets", "cab", "taxi",
    "travel", "trip", "journey", "move", "moving", "shift", "shifting", "hotel", "stay",
];

/// Older notes the new message touches that the instructions leave out,
/// as one line to add to that message for the model. Empty when none.
pub(crate) fn related(db: &Connection, text: &str, today: &str) -> rusqlite::Result<String> {
    let mut query = text.to_owned();
    if same::words(text)
        .iter()
        .any(|w| TRAVEL.contains(&w.as_str()))
    {
        query.push_str(" trip move moving travel journey");
    }
    let Some(fts) = crate::fts_query(&query) else {
        return Ok(String::new());
    };
    // Shown already: the newest notes without a day, and plans not long passed.
    let shown: BTreeSet<String> = {
        let mut stmt = db.prepare_cached(
            "SELECT id FROM memory WHERE day IS NULL ORDER BY updated_at DESC, n DESC LIMIT ?1",
        )?;
        let mut set: BTreeSet<String> = stmt
            .query_map(params![NOTES_SHOWN as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = db.prepare_cached("SELECT id, day FROM memory WHERE day IS NOT NULL")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (id, day) = row?;
            if days_between(today, &day).is_some_and(|d| d >= -PASSED_DAYS) {
                set.insert(id);
            }
        }
        set
    };
    let mut stmt = db.prepare_cached(
        "SELECT m.id, m.text, m.day FROM memory_search s JOIN memory m ON m.n = s.rowid
          WHERE memory_search MATCH ?1 ORDER BY bm25(memory_search) LIMIT 12",
    )?;
    let found = stmt
        .query_map(params![fts], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let lines: Vec<String> = found
        .into_iter()
        .filter(|(id, ..)| !shown.contains(id))
        .take(6)
        .map(|(_, text, day)| match day {
            Some(d) => format!("{d}: {}", text.replace('\n', " ")),
            None => text.replace('\n', " "),
        })
        .collect();
    if lines.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "\n\n[Older notes from memory that may matter here: {}]",
        lines.join("; ")
    ))
}

/// Whether a note holds something memory never keeps: passwords, codes,
/// card or account numbers.
pub(crate) fn secret_like(text: &str) -> bool {
    let lower = text.to_lowercase();
    let words = [
        "password",
        "passcode",
        "otp",
        "one-time code",
        "cvv",
        "upi pin",
        "atm pin",
        "pin is",
        "pin:",
        "card number",
        "account number",
        "aadhaar",
        "pan number",
    ];
    if words.iter().any(|w| lower.contains(w)) {
        return true;
    }
    if crate::codes::code_in(text).is_some() && (lower.contains("code") || lower.contains("otp")) {
        return true;
    }
    // A long run of digits, spaces or dashes between them: a card or an account.
    let mut run = 0;
    for c in text.chars() {
        if c.is_ascii_digit() {
            run += 1;
            if run >= 11 {
                return true;
            }
        } else if c != ' ' && c != '-' {
            run = 0;
        }
    }
    false
}

thread_local! {
    /// Notes saved by the reply being written on this thread.
    static SAVED: std::cell::RefCell<Vec<Remembered>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn note_saved(id: &str, text: &str) {
    SAVED.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|r| r.id != id);
        s.push(Remembered {
            id: id.into(),
            text: text.into(),
        });
    });
}

pub(crate) fn take_saved() -> Vec<Remembered> {
    SAVED.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// Saved with a message: "id\ttext" lines.
pub(crate) fn remembered_column(list: &[Remembered]) -> Option<String> {
    (!list.is_empty()).then(|| {
        list.iter()
            .map(|r| format!("{}\t{}", r.id, r.text.replace(['\n', '\t'], " ")))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

pub(crate) fn remembered_from(column: Option<String>) -> Vec<Remembered> {
    column
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, text)| Remembered {
            id: id.into(),
            text: text.into(),
        })
        .collect()
}

fn read_change(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryChange> {
    let words = |v: Option<String>| {
        v.and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v["text"].as_str().map(str::to_owned))
    };
    Ok(MemoryChange {
        n: r.get(0)?,
        memory_id: r.get(1)?,
        action: r.get(2)?,
        before: words(r.get(3)?),
        after: words(r.get(4)?),
        by: r.get(5)?,
        at: r.get(6)?,
        undone: r.get::<_, i64>(7)? != 0,
    })
}

#[uniffi::export]
impl RainCore {
    /// Save a note with its kind and the day it is about (YYYY-MM-DD), as
    /// the person typed it on the Memory screen.
    pub fn save_memory(
        &self,
        text: String,
        kind: String,
        day: Option<String>,
    ) -> Result<MemoryNote, RainError> {
        let text = not_blank(&text, "A note")?;
        let day = day_of(day.as_deref());
        let db = self.db();
        let saved = save(&db, &text, &kind_of(Some(&kind)), day.as_deref(), BY_YOU)?;
        Ok(db.query_row(
            &format!("{NOTE_SELECT} WHERE id = ?1"),
            params![saved.id],
            read_note,
        )?)
    }

    /// Changes to memory, newest first.
    pub fn memory_changes(&self, limit: u32) -> Result<Vec<MemoryChange>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT n, memory_id, action, before, after, by, at, undone FROM memory_change
              ORDER BY n DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![i64::from(limit)], read_change)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Put a note back the way it was before change `n`.
    pub fn undo_memory_change(&self, n: i64) -> Result<(), RainError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let row = tx
            .query_row(
                "SELECT memory_id, action, before, undone FROM memory_change WHERE n = ?1",
                params![n],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, action, before, undone)) = row else {
            return found(0);
        };
        if undone != 0 {
            return Ok(());
        }
        let before = before.and_then(|b| serde_json::from_str::<Value>(&b).ok());
        match (action.as_str(), before) {
            ("added", _) => {
                tx.execute("DELETE FROM memory WHERE id = ?1", params![id])?;
            }
            ("changed", Some(b)) => {
                tx.execute(
                    "UPDATE memory SET text = ?2, kind = ?3, day = ?4, updated_at = ?5 WHERE id = ?1",
                    params![id, b["text"].as_str(), b["kind"].as_str(), b["day"].as_str(), now()],
                )?;
            }
            ("forgot", Some(b)) => {
                let exists: bool = tx
                    .query_row("SELECT 1 FROM memory WHERE id = ?1", params![id], |_| {
                        Ok(true)
                    })
                    .optional()?
                    .unwrap_or(false);
                if !exists {
                    tx.execute(
                        "INSERT INTO memory (id, text, created_at, updated_at, kind, day, source)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            id,
                            b["text"].as_str().unwrap_or_default(),
                            b["created_at"].as_i64().unwrap_or_else(now),
                            now(),
                            b["kind"].as_str().unwrap_or("note"),
                            b["day"].as_str(),
                            b["source"].as_str().unwrap_or(BY_YOU)
                        ],
                    )?;
                }
            }
            _ => {}
        }
        tx.execute(
            "UPDATE memory_change SET undone = 1 WHERE n = ?1",
            params![n],
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// Handle the memory tools for the chat. The error text goes to the model.
pub(crate) fn run_tool(core: &RainCore, name: &str, input: &Value) -> Result<String, String> {
    let text_of = |key: &str| -> Option<String> {
        input[key]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let failed = |e: rusqlite::Error| RainError::from(e).to_string();
    match name {
        assist::REMEMBER => {
            let text = text_of("text").ok_or("Give `text`.")?;
            if secret_like(&text) {
                return Err("Memory never keeps passwords, codes, card or account numbers, so this wasn't saved.".into());
            }
            let kind = kind_of(input["kind"].as_str());
            let day = day_of(input["day"].as_str());
            let db = core.db();
            let saved = save(&db, &text, &kind, day.as_deref(), BY_CHAT).map_err(failed)?;
            if saved.unchanged {
                return Ok("That was already in memory.".into());
            }
            note_saved(&saved.id, &saved.text);
            Ok(if saved.updated {
                "Updated the note that was already there.".into()
            } else {
                "Saved to memory.".into()
            })
        }
        assist::UPDATE_MEMORY => {
            let tag = text_of("ref").ok_or("Give `ref`, the [m…] tag of the note.")?;
            let text = text_of("text").ok_or("Give `text`, the note as it should read now.")?;
            if secret_like(&text) {
                return Err("Memory never keeps passwords, codes, card or account numbers.".into());
            }
            let db = core.db();
            let (id, _) = by_tag(&db, &tag)
                .map_err(failed)?
                .ok_or("There's no note with that tag.")?;
            let kind = input["kind"].as_str().map(|k| kind_of(Some(k)));
            let day = if input.get("day").is_some() {
                Some(day_of(input["day"].as_str()))
            } else {
                None
            };
            change(
                &db,
                &id,
                &text,
                kind.as_deref(),
                day.as_ref().map(|d| d.as_deref()),
                BY_CHAT,
            )
            .map_err(failed)?;
            note_saved(&id, &text);
            Ok("Note updated.".into())
        }
        assist::FORGET => {
            let tag = text_of("ref").ok_or("Give `ref`, the [m…] tag of the note.")?;
            let db = core.db();
            let (id, _) = by_tag(&db, &tag)
                .map_err(failed)?
                .ok_or("There's no note with that tag.")?;
            forget(&db, &id, BY_CHAT).map_err(failed)?;
            Ok("Forgotten.".into())
        }
        _ => Err(format!("There is no tool called {name}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_date_is_the_same_note_but_another_fact_is_not() {
        assert!(near(
            "Moving from Hyderabad to Bangalore on 30 Dec",
            "Moving from Hyderabad to Bangalore, now on 31 Dec"
        ));
        assert!(near("Sister is Priya", "Sister is Priya, a doctor"));
        assert!(!near("Likes dosa", "Likes idli"));
        assert!(!near("Sister is Priya", "Brother is Ravi"));
    }

    #[test]
    fn secrets_are_never_notes() {
        assert!(secret_like("My UPI PIN is 4321"));
        assert!(secret_like("card 4111 1111 1111 1111"));
        assert!(secret_like("password is hunter2"));
        assert!(!secret_like("Moving to Bangalore on 30 Dec"));
        assert!(!secret_like("Gym at 6:30 every weekday"));
    }

    #[test]
    fn kinds_and_days_are_checked() {
        assert_eq!(kind_of(Some("Plan")), "plan");
        assert_eq!(kind_of(Some("anything")), "note");
        assert_eq!(day_of(Some("2026-12-30")).as_deref(), Some("2026-12-30"));
        assert_eq!(day_of(Some("next week")), None);
    }

    #[test]
    fn tags_find_notes() {
        let db = crate::db::open(":memory:").expect("db");
        let saved = save(
            &db,
            "Moving to Bangalore",
            "plan",
            Some("2026-12-30"),
            BY_CHAT,
        )
        .expect("save");
        let n: i64 = db
            .query_row(
                "SELECT n FROM memory WHERE id = ?1",
                params![saved.id],
                |r| r.get(0),
            )
            .expect("n");
        assert_eq!(
            by_tag(&db, &format!("m{n}")).expect("tag").map(|t| t.0),
            Some(saved.id.clone())
        );
        assert_eq!(
            by_tag(&db, &format!("[m{n}]")).expect("tag").map(|t| t.0),
            Some(saved.id)
        );
    }
}
