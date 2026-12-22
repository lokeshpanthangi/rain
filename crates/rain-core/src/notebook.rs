//! Mira's notebook, heartbeat.md: the to-dos and notes she keeps between
//! wakes. Each wake reads it first and either tells the person something
//! now or writes it down here; each chat sees it too, so she picks up where
//! she left off, like a notebook on the desk.
//!
//! It's plain markdown, one entry a line:
//! `- [ ] Call the plumber (due 2026-12-16 10:00)` is a to-do,
//! `- [x] ...` a finished one, `- Ravi lands Friday 6 pm` a note.

use serde_json::{Value, json};

use crate::{RainCore, RainError, Tool, ToolResult, assist, now};

pub(crate) const NOTEBOOK: &str = "notebook";
const KEY: &str = "heartbeat.notebook";
const AT: &str = "heartbeat.notebook_at";
/// Most entries kept: finished ones go first, then the oldest notes.
const MOST: usize = 40;
const LONGEST: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub todo: bool,
    pub done: bool,
    pub text: String,
    /// Local "YYYY-MM-DD HH:MM".
    pub due: Option<String>,
}

impl Entry {
    fn line(&self) -> String {
        let mark = match (self.todo, self.done) {
            (true, true) => "[x] ",
            (true, false) => "[ ] ",
            _ => "",
        };
        match &self.due {
            Some(d) => format!("- {mark}{} (due {d})", self.text),
            None => format!("- {mark}{}", self.text),
        }
    }
}

pub(crate) fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "))?;
            let (todo, done, rest) = if let Some(r) = l.strip_prefix("[ ] ") {
                (true, false, r)
            } else if let Some(r) = l.strip_prefix("[x] ").or_else(|| l.strip_prefix("[X] ")) {
                (true, true, r)
            } else {
                (false, false, l)
            };
            let (text, due) = match rest.rsplit_once(" (due ") {
                Some((t, d)) if d.ends_with(')') => {
                    (t.trim(), Some(d.trim_end_matches(')').trim().to_owned()))
                }
                _ => (rest.trim(), None),
            };
            (!text.is_empty()).then(|| Entry {
                todo,
                done,
                text: text.to_owned(),
                due,
            })
        })
        .collect()
}

pub(crate) fn render(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(Entry::line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Words of an entry, for telling a repeat from a new one.
fn words(text: &str) -> Vec<String> {
    let mut w: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect();
    w.sort();
    w.dedup();
    w
}

/// Whether two entries say the same thing (most of their words shared).
pub(crate) fn same(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let shared = a.iter().filter(|w| b.contains(w)).count();
    shared * 10 >= a.len().min(b.len()) * 7
}

fn trim(entries: &mut Vec<Entry>) {
    while entries.len() > MOST {
        let at = entries
            .iter()
            .position(|e| e.done)
            .or_else(|| entries.iter().position(|e| !e.todo))
            .unwrap_or(0);
        entries.remove(at);
    }
}

pub(crate) fn tool() -> Tool {
    assist::tool(
        NOTEBOOK,
        "Your notebook (heartbeat.md): the to-dos and notes you keep for them between wakes. \
         You read it every time you wake and in every chat, so write what you'll need later \
         here instead of messaging them when it can wait.\n\
         - read: the notebook, numbered.\n\
         - add: `text`, and `due` (HH:MM today, or a day and time) for a to-do you must bring up \
         then. With no `due` it's a note. A thing already there isn't added twice.\n\
         - done: `item` (its number or words) when it's dealt with.\n\
         - remove: `item` when it no longer matters.\n\
         Facts about them that last go in `memory`, timed reminders they asked for in \
         `schedule`; this is your own working list.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["read", "add", "done", "remove"] },
                "text": { "type": "string" },
                "due": { "type": "string" },
                "item": { "type": "string" }
            },
            "required": ["action"]
        }),
    )
}

fn result(id: &str, content: String, is_error: bool) -> ToolResult {
    ToolResult {
        call_id: id.to_owned(),
        content,
        is_error,
    }
}

#[uniffi::export]
impl RainCore {
    /// Mira's notebook as markdown, for the app to show.
    pub fn heartbeat_notebook(&self) -> Result<String, RainError> {
        Ok(self.setting(KEY.into())?.unwrap_or_default())
    }

    /// The notebook as the person edited it in the app.
    pub fn set_heartbeat_notebook(&self, text: String) -> Result<(), RainError> {
        let mut entries = parse(&text);
        trim(&mut entries);
        self.save_notebook(&entries)
    }
}

impl RainCore {
    pub(crate) fn notebook(&self) -> Result<Vec<Entry>, RainError> {
        Ok(parse(&self.heartbeat_notebook()?))
    }

    fn save_notebook(&self, entries: &[Entry]) -> Result<(), RainError> {
        self.set_setting(KEY.into(), render(entries))?;
        self.set_setting(AT.into(), now().to_string())
    }

    /// The notebook as a wake or a chat reads it: open entries first.
    pub(crate) fn notebook_text(&self) -> Result<Option<String>, RainError> {
        let entries = self.notebook()?;
        if entries.is_empty() {
            return Ok(None);
        }
        let mut open: Vec<&Entry> = entries.iter().filter(|e| !e.done).collect();
        open.sort_by_key(|e| (!e.todo, e.due.clone().unwrap_or_else(|| "~".into())));
        let mut lines: Vec<String> = open.iter().map(|e| e.line()).collect();
        let done = entries.iter().filter(|e| e.done).count();
        if done > 0 {
            lines.push(format!("({done} done, not shown)"));
        }
        Ok(Some(lines.join("\n")))
    }

    /// The notebook's open to-dos with a due time, as (text, due at).
    pub(crate) fn notebook_dues(&self) -> Result<Vec<(String, i64)>, RainError> {
        let clock = self.clock();
        Ok(self
            .notebook()?
            .into_iter()
            .filter(|e| e.todo && !e.done)
            .filter_map(|e| {
                let at = clock.parse(e.due.as_deref()?)?;
                Some((e.text, at))
            })
            .collect())
    }

    pub(crate) fn notebook_call(&self, id: &str, input: &Value) -> ToolResult {
        let get = |k: &str| {
            input
                .get(k)
                .and_then(|v| match v {
                    Value::String(s) => Some(s.trim().to_owned()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
        };
        let act = get("action").unwrap_or_else(|| {
            if get("text").is_some() {
                "add".into()
            } else {
                "read".into()
            }
        });
        match self.notebook_act(&act, &get) {
            Ok(line) => result(id, line, false),
            Err(e) => result(id, e, true),
        }
    }

    fn notebook_act(
        &self,
        act: &str,
        get: &dyn Fn(&str) -> Option<String>,
    ) -> Result<String, String> {
        let plain = |e: RainError| e.to_string();
        let mut entries = self.notebook().map_err(plain)?;
        let numbered = |entries: &[Entry]| {
            if entries.is_empty() {
                "Your notebook is empty.".to_owned()
            } else {
                entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| format!("{}. {}", i + 1, &e.line()[2..]))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        let find = |entries: &[Entry], item: &str| -> Option<usize> {
            if let Ok(n) = item.trim_start_matches('#').parse::<usize>() {
                return (n >= 1 && n <= entries.len()).then(|| n - 1);
            }
            entries.iter().position(|e| same(&e.text, item))
        };
        match act {
            "read" | "show" | "list" => Ok(numbered(&entries)),
            "add" | "note" | "todo" | "write" => {
                let text: String = get("text")
                    .ok_or("notebook add needs `text`.")?
                    .replace('\n', " ")
                    .chars()
                    .take(LONGEST)
                    .collect();
                if let Some(i) = entries.iter().position(|e| !e.done && same(&e.text, &text)) {
                    return Ok(format!(
                        "Already in your notebook as {}: {}. Nothing added.",
                        i + 1,
                        entries[i].text
                    ));
                }
                let due = match get("due") {
                    Some(d) => {
                        let clock = self.clock();
                        let at = if clock.parse(&d).is_some() {
                            clock.parse(&d)
                        } else {
                            crate::when::parse(&d, &clock, self.now())
                        };
                        let at = at.ok_or_else(|| {
                            format!("\"{d}\": give the due time as HH:MM or a day and a time.")
                        })?;
                        Some(format!("{} {}", clock.day(at), clock.hm(at)))
                    }
                    None => None,
                };
                let todo = due.is_some() || act == "todo";
                entries.push(Entry {
                    todo,
                    done: false,
                    text: text.clone(),
                    due: due.clone(),
                });
                trim(&mut entries);
                self.save_notebook(&entries).map_err(plain)?;
                Ok(match due {
                    Some(d) => format!("Added to your notebook: {text} (due {d})."),
                    None => format!("Added to your notebook: {text}."),
                })
            }
            "done" | "tick" | "complete" => {
                let item = get("item")
                    .or_else(|| get("text"))
                    .ok_or("done needs `item`.")?;
                let i = find(&entries, &item).ok_or_else(|| {
                    format!(
                        "No entry like \"{item}\". Your notebook:\n{}",
                        numbered(&entries)
                    )
                })?;
                entries[i].done = true;
                entries[i].todo = true;
                let text = entries[i].text.clone();
                self.save_notebook(&entries).map_err(plain)?;
                Ok(format!("Ticked off: {text}."))
            }
            "remove" | "delete" | "forget" => {
                let item = get("item")
                    .or_else(|| get("text"))
                    .ok_or("remove needs `item`.")?;
                let i = find(&entries, &item).ok_or_else(|| {
                    format!(
                        "No entry like \"{item}\". Your notebook:\n{}",
                        numbered(&entries)
                    )
                })?;
                let gone = entries.remove(i);
                self.save_notebook(&entries).map_err(plain)?;
                Ok(format!("Removed: {}.", gone.text))
            }
            other => Err(format!(
                "\"{other}\": the notebook takes read, add, done or remove."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notebook_reads_back_as_it_was_written() {
        let text = "- [ ] Call the plumber (due 2026-12-16 10:00)\n- [x] Pay rent\n- Ravi lands Friday 6 pm";
        let entries = parse(text);
        assert_eq!(entries.len(), 3);
        assert!(entries[0].todo && !entries[0].done);
        assert_eq!(entries[0].due.as_deref(), Some("2026-12-16 10:00"));
        assert!(entries[1].done);
        assert!(!entries[2].todo);
        assert_eq!(render(&entries), text);
    }

    #[test]
    fn a_repeat_is_told_from_a_new_entry() {
        assert!(same(
            "Ravi lands Friday at 6 pm",
            "ravi lands on friday 6pm"
        ));
        assert!(!same("Ravi lands Friday", "Pay the electricity bill"));
    }

    #[test]
    fn finished_entries_go_first_when_it_is_full() {
        let mut entries: Vec<Entry> = (0..MOST + 1)
            .map(|i| Entry {
                todo: true,
                done: i == 5,
                text: format!("thing {i}"),
                due: None,
            })
            .collect();
        trim(&mut entries);
        assert_eq!(entries.len(), MOST);
        assert!(entries.iter().all(|e| !e.done));
    }
}
