//! Long chats stay within what the model can read.
//!
//! A chat keeps every message, but the model gets a short summary of the
//! older ones plus the newest messages whole. The summary changes only when
//! the chat grows past its budget, so between those moments the start of
//! every request is the same and prompt caches (the provider's, or the
//! phone model's own memory of what it read) keep hitting it.

use std::sync::Arc;

use rusqlite::{Connection, params};

use crate::{
    LocalModel, ModelChoice, Provider, RainCore, RainError, Role, TOOLS_NOTE, strip_notes,
};

/// The longest summary kept, in characters.
const SUMMARY_MAX: usize = 4_000;
/// A cloud chat is summed up once its messages pass this many characters
/// (about 30,000 tokens), and keeps about a third of that whole.
const CLOUD_BUDGET: usize = 120_000;
/// The phone model reads 4,096 tokens, a quarter of them kept for the reply.
const PHONE_TOKENS: usize = 3_072;
/// Fewest messages kept whole, however long they are.
const KEEP_AT_LEAST: usize = 4;
/// What the phone model folds in at a time, so each pass fits its context.
const PHONE_CHUNK: usize = 5_000;

/// How much of the chat the model can take, in characters.
pub(crate) fn budget(choice: &ModelChoice, instructions: &str) -> Option<usize> {
    match choice.provider {
        Provider::Echo => None,
        Provider::OnDevice => {
            // About three characters to a token, to be safe in any language.
            let system = instructions.len() / 3 + 64;
            Some(PHONE_TOKENS.saturating_sub(system).max(500) * 3)
        }
        _ => Some(CLOUD_BUDGET),
    }
}

/// The note the model reads in place of the older messages.
pub(crate) fn summary_turn(summary: &str) -> String {
    format!("[Earlier in this chat, summed up:\n{summary}]")
}

pub(crate) struct Row {
    pub rowid: i64,
    pub role: Role,
    pub text: String,
}

/// The chat's summary and the messages after it, oldest first.
pub(crate) fn unsummed(
    db: &Connection,
    conversation_id: &str,
) -> rusqlite::Result<(String, Vec<Row>)> {
    let (summary, upto): (String, i64) = db.query_row(
        "SELECT summary, summary_upto FROM conversation WHERE id = ?1",
        params![conversation_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut stmt = db.prepare_cached(
        "SELECT rowid, role, text, tools FROM message
          WHERE conversation_id = ?1 AND rowid > ?2 ORDER BY rowid",
    )?;
    let rows = stmt
        .query_map(params![conversation_id, upto], |r| {
            let mut text = strip_notes(&r.get::<_, String>(2)?);
            if let Some(used) = r.get::<_, Option<String>>(3)?.filter(|t| !t.is_empty()) {
                text.push_str(&format!("\n\n{TOOLS_NOTE}{used}]"));
            }
            Ok(Row {
                rowid: r.get(0)?,
                role: Role::parse(&r.get::<_, String>(1)?),
                text,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((summary, rows))
}

/// Where to cut: messages before the returned index get summed up. Keeps
/// the newest messages up to `keep` characters, at least [`KEEP_AT_LEAST`],
/// and starts what's kept at one of the person's messages.
pub(crate) fn cut(rows: &[Row], keep: usize) -> usize {
    let mut used = 0;
    let mut at = rows.len();
    while at > 0 {
        let next = used + rows[at - 1].text.len();
        if next > keep && rows.len() - at >= KEEP_AT_LEAST {
            break;
        }
        used = next;
        at -= 1;
    }
    // The kept part starts with the person, so the summary leads into them.
    while at < rows.len() && rows[at].role != Role::User {
        at += 1;
    }
    if rows.len() - at < 2 { 0 } else { at }
}

/// The older messages as the summariser reads them.
pub(crate) fn transcript(rows: &[Row], assistant: &str) -> String {
    let mut out = String::new();
    for row in rows {
        let who = if row.role == Role::Assistant {
            assistant
        } else {
            "Person"
        };
        out.push_str(&format!("{who}: {}\n\n", row.text.trim()));
    }
    out
}

fn summariser(assistant: &str) -> String {
    format!(
        "You keep the running summary of a chat between a person and their assistant, \
         {assistant}, so {assistant} can carry on without the older messages. Write short \
         plain lines, under 500 words. Keep what the person asked for and decided, their \
         preferences, names, dates, times, places, amounts and numbers, links and files they \
         gave or {assistant} made, what tools did and found that still matters, what \
         {assistant} promised, and anything still open. Drop greetings, small talk and \
         anything settled that no longer matters. Never write passwords, codes, card or \
         account numbers. Write only the summary."
    )
}

fn ask(summary: &str, folded: &str) -> String {
    let before = if summary.trim().is_empty() {
        "(nothing yet)"
    } else {
        summary.trim()
    };
    format!("The summary so far:\n{before}\n\nOlder messages to fold in:\n{folded}")
}

/// Cuts at a character boundary.
fn clip(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut at = most;
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    &text[..at]
}

impl RainCore {
    /// Sums up a chat's older messages when it's longer than `budget`.
    /// Returns whether the summary changed. A model that can't sum up
    /// leaves the chat as it was; the caller then drops the oldest turns.
    pub(crate) fn compact_chat(
        &self,
        conversation_id: &str,
        choice: &ModelChoice,
        local_model: Option<&Arc<dyn LocalModel>>,
        budget: usize,
    ) -> Result<bool, RainError> {
        let (summary, rows) = unsummed(&self.db(), conversation_id)?;
        let total: usize = summary.len() + rows.iter().map(|r| r.text.len()).sum::<usize>();
        if total <= budget {
            return Ok(false);
        }
        let at = cut(&rows, budget / 3);
        if at == 0 {
            return Ok(false);
        }
        let assistant = crate::assistant_name(&self.db())?;
        let text = transcript(&rows[..at], &assistant);
        // The phone model folds a piece at a time; a cloud model takes it all.
        let chunk = if choice.provider == Provider::OnDevice {
            PHONE_CHUNK
        } else {
            usize::MAX
        };
        let mut next = summary.clone();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let piece = clip(rest, chunk);
            let piece = if piece.is_empty() { rest } else { piece };
            rest = &rest[piece.len()..];
            let Some(made) = self.ask_model(
                choice,
                local_model,
                summariser(&assistant),
                ask(&next, piece),
            )?
            else {
                return Ok(false);
            };
            let made = strip_notes(&made);
            if made.trim().is_empty() {
                return Ok(false);
            }
            next = clip(made.trim(), SUMMARY_MAX).to_owned();
        }
        let upto = rows[at - 1].rowid;
        self.db().execute(
            "UPDATE conversation SET summary = ?2, summary_upto = ?3 WHERE id = ?1",
            params![conversation_id, next, upto],
        )?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(rowid: i64, role: Role, len: usize) -> Row {
        Row {
            rowid,
            role,
            text: "x".repeat(len),
        }
    }

    #[test]
    fn the_cut_keeps_the_newest_and_starts_with_the_person() {
        let rows: Vec<Row> = (0..10)
            .map(|i| {
                row(
                    i,
                    if i % 2 == 0 {
                        Role::User
                    } else {
                        Role::Assistant
                    },
                    100,
                )
            })
            .collect();
        // Room for three: at least four stay, starting with the person.
        let at = cut(&rows, 300);
        assert_eq!(at, 6);
        assert_eq!(rows[at].role, Role::User);
        // Room for all: nothing to sum up.
        assert_eq!(cut(&rows, 10_000), 0);
        // Room for five: the cut moves on to the next of the person's messages.
        assert_eq!(cut(&rows, 500), 6);
    }

    #[test]
    fn budgets_fit_the_model() {
        let phone = ModelChoice {
            provider: Provider::OnDevice,
            model: "gemma-4-e2b".into(),
            api_key: None,
            base_url: None,
        };
        let small = budget(&phone, &"i".repeat(3_000)).expect("phone");
        assert!(small < 9_000 && small > 4_000, "{small}");
        let echo = ModelChoice {
            provider: Provider::Echo,
            model: String::new(),
            api_key: None,
            base_url: None,
        };
        assert!(budget(&echo, "").is_none());
    }

    #[test]
    fn clip_never_splits_a_character() {
        assert_eq!(clip("héllo", 2), "h");
        assert_eq!(clip("hi", 10), "hi");
    }
}
