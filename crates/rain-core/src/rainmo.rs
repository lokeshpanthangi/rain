//! RAINMO, RAIN's memory optimization: a quiet pass, on a schedule the
//! person sets, that reads the chats since the last pass and tidies memory.
//!
//! The model only proposes changes. Each one is checked before it lands:
//! it must quote the person's own words from the messages read, hold no
//! secret, fit in a short note, and not repeat a note already kept. A
//! correction changes the old note instead of adding a second one. Every
//! change is logged, so the Memory screen can undo it.

use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::{LocalModel, ModelChoice, Provider, RainCore, RainError, memory, now, wire_for};

const UPTO: &str = "rainmo.upto";
const EVERY: &str = "rainmo.every";
const WIFI: &str = "rainmo.wifi";
const CHARGING: &str = "rainmo.charging";
const LAST_RUN: &str = "rainmo.last_run";
const LAST_CHANGES: &str = "rainmo.last_changes";
const FAILS: &str = "rainmo.fails";

/// Minutes between passes the person can pick; 0 is off.
pub(crate) const EVERY_CHOICES: &[u32] = &[0, 5, 15, 30, 60];
const DEFAULT_EVERY: u32 = 30;

/// Most messages and characters one pass reads, for a cloud model and for
/// one on the phone, whose context is small.
const CLOUD_MESSAGES: usize = 80;
const CLOUD_CHARS: usize = 12_000;
const PHONE_MESSAGES: usize = 20;
const PHONE_CHARS: usize = 3_000;
/// On the first pass, how far back it reads.
const FIRST_LOOK_BACK: i64 = 60;
/// Most notes shown to the model, and most changes one pass makes.
const NOTES_SHOWN: usize = 150;
const MAX_CHANGES: usize = 10;
/// The longest note RAINMO writes.
const NOTE_CHARS: usize = 200;

static RUNNING: Mutex<()> = Mutex::new(());

/// What one pass did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RainmoReport {
    /// False when there was nothing new to read, or no model, or a pass was
    /// already running.
    pub ran: bool,
    /// Messages read.
    pub read: u32,
    /// What changed, in words, like "Added: Moving to Bangalore on Dec 30".
    pub changes: Vec<String>,
    /// More messages wait for the next pass.
    pub more: bool,
}

/// How RAINMO runs, for Settings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RainmoSettings {
    /// Minutes between passes: 0 (off), 5, 15, 30 or 60.
    pub every_minutes: u32,
    pub wifi_only: bool,
    pub charging_only: bool,
    /// When the last pass ran, unix seconds.
    pub last_run: Option<i64>,
    /// Changes the last pass made.
    pub last_changes: u32,
}

fn get(db: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT value FROM setting WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
}

fn put(db: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO setting (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Lowercase words and digits only, single spaces: how a quote is matched.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `quote` is the person's own words from one of `theirs`.
fn quoted(quote: &str, theirs: &[String]) -> bool {
    let q = plain(quote);
    q.split(' ').count() >= 2 && theirs.iter().any(|t| t.contains(&q))
}

/// The JSON object in a model's answer, even with words around it.
fn json_in(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start)
        .then(|| serde_json::from_str(&text[start..=end]).ok())
        .flatten()
}

const SYSTEM: &str = "You tidy the memory of a personal assistant app called RAIN. You read \
new chat messages and the notes already kept, and you answer with changes as JSON only.

Keep: lasting facts about the person (who they are, work, home, the people in their life by \
name, places, likes and dislikes, habits), and plans and events with their day (trips, moves, \
appointments, deadlines, birthdays).
Don't keep: small talk, one-off questions, what the assistant said that the person didn't \
confirm, anything that will be stale by tomorrow, guesses, secrets (passwords, codes, PINs, \
card, account or ID numbers), or health details unless the person asked to remember them.

Each note: one fact, short, about the person in the third person, under 200 characters, with \
names, places and dates spelled out. A plan or event gets its day as YYYY-MM-DD, worked out \
from the date its message was sent.
If a note already says it, change nothing. If the person corrected or changed something, \
update that note rather than add one. If a plan was called off, forget it. If two notes say \
the same thing, update one and forget the other.
Every add and update needs quote: the person's own words from the messages, copied exactly, \
that show it. A forget needs quote too, unless it drops a note that another note repeats.

Answer with only this JSON:
{\"changes\":[{\"op\":\"add\",\"kind\":\"plan\",\"day\":\"2026-12-30\",\"text\":\"Moving from Hyderabad to Bangalore\",\"quote\":\"moving from hyd to bangalore on 30 dec\"},{\"op\":\"update\",\"ref\":\"m12\",\"kind\":\"about\",\"text\":\"...\",\"quote\":\"...\"},{\"op\":\"forget\",\"ref\":\"m7\",\"quote\":\"...\"}]}
kind is one of about, person, place, plan, like, habit, note. Answer {\"changes\":[]} when \
nothing needs to change, which is often.";

/// One proposed change that passed every check.
#[derive(Debug, PartialEq)]
enum Change {
    Add {
        kind: String,
        day: Option<String>,
        text: String,
    },
    Update {
        id: String,
        old: String,
        kind: String,
        day: Option<String>,
        text: String,
    },
    Forget {
        id: String,
        old: String,
    },
}

/// Check what the model proposed. `theirs`: the person's messages that were
/// read, as [`plain`] text. Anything that fails a check is dropped.
fn checked(db: &Connection, answer: &Value, theirs: &[String]) -> rusqlite::Result<Vec<Change>> {
    let Some(list) = answer["changes"].as_array() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut touched: Vec<String> = Vec::new();
    for item in list {
        if out.len() >= MAX_CHANGES {
            break;
        }
        let s = |k: &str| item[k].as_str().unwrap_or_default().trim().to_owned();
        let (op, text, quote) = (s("op"), s("text"), s("quote"));
        let has_quote = quoted(&quote, theirs);
        let text_ok = !text.is_empty()
            && text.chars().count() <= NOTE_CHARS
            && !memory::secret_like(&text)
            && !memory::secret_like(&quote);
        let kind = memory::kind_of(item["kind"].as_str());
        let day = memory::day_of(item["day"].as_str());
        if item["day"].as_str().is_some_and(|d| !d.trim().is_empty()) && day.is_none() {
            continue;
        }
        match op.as_str() {
            "add" if has_quote && text_ok => {
                if memory::twin(db, &text, &kind)?
                    .is_some_and(|(_, old)| plain(&old) == plain(&text))
                {
                    continue;
                }
                if out
                    .iter()
                    .any(|c| matches!(c, Change::Add { text: t, .. } if memory::near(t, &text)))
                {
                    continue;
                }
                out.push(Change::Add { kind, day, text });
            }
            "update" if has_quote && text_ok => {
                let Some((id, old)) = memory::by_tag(db, &s("ref"))? else {
                    continue;
                };
                if touched.contains(&id) || plain(&old) == plain(&text) {
                    continue;
                }
                touched.push(id.clone());
                out.push(Change::Update {
                    id,
                    old,
                    kind,
                    day,
                    text,
                });
            }
            "forget" => {
                let Some((id, old)) = memory::by_tag(db, &s("ref"))? else {
                    continue;
                };
                if touched.contains(&id) {
                    continue;
                }
                // Without the person's words, only a repeat of another note goes.
                if !has_quote && !repeated(db, &id, &old, &touched)? {
                    continue;
                }
                touched.push(id.clone());
                out.push(Change::Forget { id, old });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Whether another note, one that stays, says what `old` says.
fn repeated(db: &Connection, id: &str, old: &str, going: &[String]) -> rusqlite::Result<bool> {
    let mut stmt = db.prepare_cached("SELECT id, text FROM memory WHERE id != ?1")?;
    let rows = stmt.query_map(params![id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (other, text) = row?;
        if !going.contains(&other) && memory::near(&text, old) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl RainCore {
    #[allow(clippy::type_complexity)]
    fn rainmo_window(
        &self,
        cloud: bool,
    ) -> Result<(Vec<(i64, String, String, i64)>, bool, i64), RainError> {
        let db = self.db();
        let top: i64 = db.query_row("SELECT COALESCE(MAX(rowid), 0) FROM message", [], |r| {
            r.get(0)
        })?;
        let upto = match get(&db, UPTO)?.and_then(|v| v.parse::<i64>().ok()) {
            Some(n) => n,
            None => {
                let start = (top - FIRST_LOOK_BACK).max(0);
                put(&db, UPTO, &start.to_string())?;
                start
            }
        };
        let (most, chars) = if cloud {
            (CLOUD_MESSAGES, CLOUD_CHARS)
        } else {
            (PHONE_MESSAGES, PHONE_CHARS)
        };
        let mut stmt = db.prepare_cached(
            "SELECT rowid, role, text, created_at FROM message WHERE rowid > ?1 AND hidden = 0
              ORDER BY rowid LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![upto, (most + 1) as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        let mut list = Vec::new();
        let mut used = 0;
        let mut more = false;
        for row in rows {
            let (n, role, text, at) = row?;
            let text = crate::strip_notes(&text);
            let text: String = text.chars().take(1_200).collect();
            if list.len() >= most || (used + text.len() > chars && !list.is_empty()) {
                more = true;
                break;
            }
            used += text.len();
            list.push((n, role, text, at));
        }
        Ok((list, more, upto))
    }
}

#[uniffi::export]
impl RainCore {
    /// How RAINMO runs, for Settings and for scheduling its passes.
    pub fn rainmo_settings(&self) -> Result<RainmoSettings, RainError> {
        let db = self.db();
        let every = get(&db, EVERY)?
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|m| EVERY_CHOICES.contains(m))
            .unwrap_or(DEFAULT_EVERY);
        Ok(RainmoSettings {
            every_minutes: every,
            wifi_only: get(&db, WIFI)?.as_deref() == Some("1"),
            charging_only: get(&db, CHARGING)?.as_deref() == Some("1"),
            last_run: get(&db, LAST_RUN)?.and_then(|v| v.parse().ok()),
            last_changes: get(&db, LAST_CHANGES)?
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
        })
    }

    /// Set how often RAINMO runs (0 is off, or 5, 15, 30, 60 minutes) and
    /// whether it waits for Wi-Fi or charging.
    pub fn set_rainmo(
        &self,
        every_minutes: u32,
        wifi_only: bool,
        charging_only: bool,
    ) -> Result<(), RainError> {
        if !EVERY_CHOICES.contains(&every_minutes) {
            return Err(RainError::InvalidInput {
                reason: "RAINMO runs every 5, 15, 30 or 60 minutes, or is off.".into(),
            });
        }
        let db = self.db();
        put(&db, EVERY, &every_minutes.to_string())?;
        put(&db, WIFI, if wifi_only { "1" } else { "0" })?;
        put(&db, CHARGING, if charging_only { "1" } else { "0" })?;
        Ok(())
    }

    /// Messages RAINMO hasn't read yet.
    pub fn rainmo_waiting(&self) -> Result<u32, RainError> {
        let db = self.db();
        let top: i64 = db.query_row("SELECT COALESCE(MAX(rowid), 0) FROM message", [], |r| {
            r.get(0)
        })?;
        let upto = get(&db, UPTO)?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or((top - FIRST_LOOK_BACK).max(0));
        Ok(db.query_row(
            "SELECT COUNT(*) FROM message WHERE rowid > ?1",
            params![upto],
            |r| r.get::<_, i64>(0),
        )? as u32)
    }

    /// One RAINMO pass: read the chats since the last pass and tidy memory.
    /// Blocks while the model works. Safe to call often: with nothing new,
    /// it returns at once.
    pub fn rainmo_pass(
        &self,
        choice: ModelChoice,
        local_model: Option<Arc<dyn LocalModel>>,
    ) -> Result<RainmoReport, RainError> {
        let idle = RainmoReport {
            ran: false,
            read: 0,
            changes: Vec::new(),
            more: false,
        };
        let Ok(_one) = RUNNING.try_lock() else {
            return Ok(idle);
        };
        if choice.provider == Provider::Echo {
            return Ok(idle);
        }
        let cloud = wire_for(&choice)?.is_some();
        let (window, more, _) = self.rainmo_window(cloud)?;
        // Only the person's words make memory, so a window without them is done.
        let Some(last) = window.last().map(|w| w.0) else {
            return Ok(idle);
        };
        let clock = self.clock();
        let theirs: Vec<String> = window
            .iter()
            .filter(|w| w.1 == "user")
            .map(|w| plain(&w.2))
            .collect();
        let advance = |changes: usize| -> Result<(), RainError> {
            let db = self.db();
            put(&db, UPTO, &last.to_string())?;
            put(&db, LAST_RUN, &now().to_string())?;
            put(&db, LAST_CHANGES, &changes.to_string())?;
            put(&db, FAILS, "0")?;
            Ok(())
        };
        if theirs.is_empty() {
            advance(0)?;
            return Ok(RainmoReport {
                ran: true,
                read: window.len() as u32,
                changes: Vec::new(),
                more,
            });
        }

        let notes = {
            let db = self.db();
            let mut stmt = db.prepare_cached(&format!(
                "{} ORDER BY updated_at DESC LIMIT {NOTES_SHOWN}",
                memory::NOTE_SELECT
            ))?;
            let rows = stmt.query_map([], memory::read_note)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut prompt = format!("Today is {}.\n\n# Notes kept now\n", clock.day(now()));
        if notes.is_empty() {
            prompt.push_str("(none yet)\n");
        }
        for n in &notes {
            let day = n
                .day
                .as_deref()
                .map(|d| format!(", {d}"))
                .unwrap_or_default();
            prompt.push_str(&format!("[{}] ({}{day}) {}\n", n.tag, n.kind, n.text));
        }
        prompt.push_str("\n# New messages, oldest first\n");
        for (_, role, text, at) in &window {
            let who = if role == "user" {
                "Person"
            } else {
                "Assistant"
            };
            prompt.push_str(&format!(
                "[{who}, sent {}] {}\n",
                clock.day(*at),
                text.trim()
            ));
        }

        let answer = self.ask_model(&choice, local_model.as_ref(), SYSTEM.to_owned(), prompt)?;
        let Some(answer) = answer.as_deref().and_then(json_in) else {
            // A garbled answer: try once more next time, then move on.
            let db = self.db();
            let fails = get(&db, FAILS)?
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0)
                + 1;
            drop(db);
            if fails >= 2 {
                advance(0)?;
            } else {
                put(&self.db(), FAILS, &fails.to_string())?;
            }
            return Ok(RainmoReport {
                ran: true,
                read: window.len() as u32,
                changes: Vec::new(),
                more,
            });
        };

        let mut said = Vec::new();
        {
            let mut db = self.db();
            let tx = db.transaction()?;
            for change in checked(&tx, &answer, &theirs)? {
                match change {
                    Change::Add { kind, day, text } => {
                        let saved =
                            memory::save(&tx, &text, &kind, day.as_deref(), memory::BY_RAINMO)?;
                        if !saved.unchanged {
                            said.push(format!("Added: {text}"));
                        }
                    }
                    Change::Update {
                        id,
                        old,
                        kind,
                        day,
                        text,
                    } => {
                        memory::change(
                            &tx,
                            &id,
                            &text,
                            Some(&kind),
                            Some(day.as_deref()),
                            memory::BY_RAINMO,
                        )?;
                        said.push(format!("Changed: {old} → {text}"));
                    }
                    Change::Forget { id, old } => {
                        memory::forget(&tx, &id, memory::BY_RAINMO)?;
                        said.push(format!("Forgot: {old}"));
                    }
                }
            }
            tx.commit()?;
        }
        advance(said.len())?;
        Ok(RainmoReport {
            ran: true,
            read: window.len() as u32,
            changes: said,
            more,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db() -> Connection {
        crate::db::open(":memory:").expect("test")
    }

    #[test]
    fn quotes_must_be_their_own_words() {
        let theirs = vec![plain("I'm moving from Hyd to Bangalore on 30 Dec!")];
        assert!(quoted("moving from hyd to Bangalore", &theirs));
        assert!(quoted("Moving from Hyd, to Bangalore", &theirs));
        assert!(!quoted("moving to Chennai", &theirs));
        assert!(!quoted("moving", &theirs));
    }

    #[test]
    fn json_is_found_inside_words() {
        let v = json_in("Sure! {\"changes\": []} done").expect("test");
        assert!(v["changes"].as_array().expect("test").is_empty());
        assert!(json_in("no json").is_none());
    }

    #[test]
    fn only_checked_changes_land() {
        let db = db();
        let theirs = vec![
            plain("moving from hyd to bangalore on 30 dec"),
            plain("my otp is 482913"),
        ];
        let answer = json!({"changes": [
            {"op": "add", "kind": "plan", "day": "2026-12-30", "text": "Moving from Hyderabad to Bangalore", "quote": "moving from hyd to bangalore"},
            {"op": "add", "kind": "note", "text": "Likes chess", "quote": "I love chess"},
            {"op": "add", "kind": "note", "text": "OTP is 482913", "quote": "my otp is 482913"},
            {"op": "add", "kind": "plan", "day": "30th", "text": "Trip", "quote": "on 30 dec"},
            {"op": "forget", "ref": "m99", "quote": "moving from hyd"}
        ]});
        let out = checked(&db, &answer, &theirs).expect("test");
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0], Change::Add { day: Some(d), .. } if d == "2026-12-30"));
    }

    #[test]
    fn a_repeat_goes_without_a_quote_but_a_lone_note_stays() {
        let db = db();
        memory::save(
            &db,
            "Works at sane.ai as a founder",
            "about",
            None,
            memory::BY_YOU,
        )
        .expect("test");
        db.execute(
            "INSERT INTO memory (id, text, created_at, updated_at, kind) VALUES ('b', 'Founder, works at sane.ai', 1, 1, 'about')",
            [],
        )
        .expect("test");
        db.execute(
            "INSERT INTO memory (id, text, created_at, updated_at, kind) VALUES ('c', 'Has a dog named Bruno', 1, 1, 'about')",
            [],
        )
        .expect("test");
        let n_b: i64 = db
            .query_row("SELECT n FROM memory WHERE id = 'b'", [], |r| r.get(0))
            .expect("test");
        let n_c: i64 = db
            .query_row("SELECT n FROM memory WHERE id = 'c'", [], |r| r.get(0))
            .expect("test");
        let answer = json!({"changes": [
            {"op": "forget", "ref": format!("m{n_b}")},
            {"op": "forget", "ref": format!("m{n_c}")}
        ]});
        let out = checked(&db, &answer, &[]).expect("test");
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0], Change::Forget { id, .. } if id == "b"));
    }
}
