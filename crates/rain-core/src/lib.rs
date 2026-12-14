//! RAIN on the phone.
//!
//! One SQLite file holds everything the assistant knows: chats, memory
//! notes, routines, usage and preferences. Replies come from a cloud model
//! called directly with the person's own key, from the phone's own model
//! (the app plugs it in through [`LocalModel`]), or from the built-in echo.
//! There is no server of ours anywhere.
//!
//! The whole surface is [`RainCore`]; UniFFI turns it into Kotlin for the
//! Android app and Swift for the iPhone app. Calls block, so the apps call
//! them off the main thread. The core starts no threads of its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rain_llm::{LlmError, PriceTable, Request, Turn, TurnRole};
use rusqlite::{Connection, OptionalExtension, params};

mod db;
mod model;

uniffi::setup_scaffolding!();

/// Messages from the conversation sent to the model with each new message.
const CONTEXT_MESSAGES: usize = 40;
/// Memory notes in the instructions, newest first, and the most text they take.
const MEMORY_NOTES: usize = 40;
const MEMORY_CHARS: usize = 6_000;
/// The shortest gap between two runs of a routine. Phones won't wake an app
/// more often than about every 15 minutes anyway.
pub const MIN_ROUTINE_MINUTES: u32 = 15;

const INSTRUCTIONS: &str = "You are RAIN, a personal assistant that lives on this person's phone. \
Answer plainly, in everyday words, and keep replies short unless they ask for more. \
Say so when you are not sure. You cannot send messages, spend money or act outside \
this chat; if they ask for that, tell them what to do instead.";

// ---------------------------------------------------------------------------
// Types the apps see
// ---------------------------------------------------------------------------

/// Why a call failed. Every variant carries text that can be shown as is.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum RainError {
    #[error("{message}")]
    Storage { message: String },
    #[error("That item no longer exists.")]
    NotFound,
    #[error("{message}")]
    InvalidInput { message: String },
    #[error("{message}")]
    RateLimited {
        message: String,
        retry_after_secs: Option<u64>,
    },
    #[error("{message}")]
    Model { message: String },
    #[error("{message}")]
    Network { message: String },
    #[error("This phone has no on-device model. Pick a cloud model in Settings.")]
    NoLocalModel,
    #[error("{message}")]
    Callback { message: String },
}

impl From<rusqlite::Error> for RainError {
    fn from(err: rusqlite::Error) -> Self {
        match err {
            rusqlite::Error::QueryReturnedNoRows => Self::NotFound,
            other => Self::Storage {
                message: format!("Couldn't read or save on this phone: {other}"),
            },
        }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for RainError {
    fn from(err: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Callback {
            message: err.reason,
        }
    }
}

impl From<LlmError> for RainError {
    fn from(err: LlmError) -> Self {
        let message = err.to_string();
        match err {
            LlmError::RateLimited { retry_after, .. } => Self::RateLimited {
                message,
                retry_after_secs: retry_after.map(|d| d.as_secs()),
            },
            LlmError::Network(_) | LlmError::Timeout => Self::Network { message },
            _ => Self::Model { message },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    fn parse(text: &str) -> Self {
        if text == "assistant" {
            Self::Assistant
        } else {
            Self::User
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// The start of the newest message, for the chat list.
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub role: Role,
    pub text: String,
    /// The model that wrote it, for replies.
    pub model: Option<String>,
    pub created_at: i64,
}

/// One turn handed to the on-device model.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatTurn {
    pub role: Role,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MemoryNote {
    pub id: String,
    pub text: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Routine {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub every_minutes: u32,
    pub enabled: bool,
    /// The chat its replies go to, made on the first run.
    pub conversation_id: Option<String>,
    pub last_run_at: Option<i64>,
    pub next_run_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct UsageTotals {
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Millionths of a US dollar, for the calls with a known price.
    pub cost_micro_usd: u64,
    /// Calls to models with no known price.
    pub unpriced_calls: u64,
}

/// Where a reply comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Provider {
    /// Says the message back. Needs nothing; for trying the app.
    Echo,
    /// The phone's own model, through [`LocalModel`].
    OnDevice,
    Anthropic,
    /// OpenAI, or any server that speaks its chat format (set `base_url`).
    OpenAi,
    Gemini,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Echo => "echo",
            Self::OnDevice => "on-device",
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Gemini => "gemini",
        }
    }
}

/// The model for one call. The key comes from the phone's secure store for
/// this call only; the core never saves or logs it.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct ModelChoice {
    pub provider: Provider,
    /// Blank means the provider's default (Claude Haiku 5.5 for Anthropic).
    pub model: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
}

impl std::fmt::Debug for ModelChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelChoice")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "(hidden)"))
            .field("base_url", &self.base_url)
            .finish()
    }
}

/// Receives the reply as it is written.
#[uniffi::export(with_foreign)]
pub trait ReplyListener: Send + Sync {
    /// More reply text. Return false to stop the reply here.
    fn on_text(&self, text: String) -> bool;
}

/// The phone's own model, implemented by the app (Gemini Nano on Android,
/// Apple's Foundation Models on iPhone).
#[uniffi::export(with_foreign)]
pub trait LocalModel: Send + Sync {
    /// Whether the model can answer right now (downloaded, supported).
    fn is_available(&self) -> bool;
    /// Write a reply, passing pieces to `listener` as they come, and return
    /// the whole reply. Stop early when `listener.on_text` returns false.
    fn generate(
        &self,
        instructions: String,
        turns: Vec<ChatTurn>,
        listener: Arc<dyn ReplyListener>,
    ) -> Result<String, RainError>;
}

// ---------------------------------------------------------------------------
// The core
// ---------------------------------------------------------------------------

/// Everything RAIN does on the phone. Open one per app and share it.
#[derive(uniffi::Object)]
pub struct RainCore {
    db: Mutex<Connection>,
    http: ureq::Agent,
    prices: PriceTable,
    cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for RainCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RainCore").finish_non_exhaustive()
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn new_id() -> String {
    ulid::Ulid::generate().to_string()
}

fn title_from(text: &str) -> String {
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    if line.chars().count() <= 60 {
        return line.to_owned();
    }
    let cut: String = line.chars().take(59).collect();
    format!("{}…", cut.trim_end())
}

fn not_blank(text: &str, what: &str) -> Result<String, RainError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(RainError::InvalidInput {
            message: format!("{what} can't be empty."),
        })
    } else {
        Ok(trimmed.to_owned())
    }
}

/// Passes reply text to the app and stops when the app or `cancel` says so.
struct Relay {
    inner: Arc<dyn ReplyListener>,
    cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay").finish_non_exhaustive()
    }
}

impl ReplyListener for Relay {
    fn on_text(&self, text: String) -> bool {
        !self.cancel.load(Ordering::Relaxed) && self.inner.on_text(text)
    }
}

#[uniffi::export]
impl RainCore {
    /// Open the database file at `path`, creating it on first use.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<Self>, RainError> {
        let conn = db::open(&path)?;
        Ok(Arc::new(Self {
            db: Mutex::new(conn),
            http: model::agent(),
            prices: model::prices(),
            cancel: Arc::new(AtomicBool::new(false)),
        }))
    }

    // --- Chats --------------------------------------------------------------

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT c.id, c.title, c.created_at, c.updated_at,
                    (SELECT substr(m.text, 1, 120) FROM message m
                      WHERE m.conversation_id = c.id ORDER BY m.rowid DESC LIMIT 1)
               FROM conversation c
              ORDER BY c.updated_at DESC, c.rowid DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Conversation {
                id: r.get(0)?,
                title: r.get(1)?,
                created_at: r.get(2)?,
                updated_at: r.get(3)?,
                preview: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A new, empty chat. Its title comes from the first message.
    pub fn create_conversation(&self) -> Result<Conversation, RainError> {
        let at = now();
        let conversation = Conversation {
            id: new_id(),
            title: NEW_CHAT.to_owned(),
            created_at: at,
            updated_at: at,
            preview: None,
        };
        self.db().execute(
            "INSERT INTO conversation (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![conversation.id, conversation.title, at],
        )?;
        Ok(conversation)
    }

    pub fn rename_conversation(&self, id: String, title: String) -> Result<(), RainError> {
        let title = not_blank(&title, "A chat name")?;
        let changed = self.db().execute(
            "UPDATE conversation SET title = ?2 WHERE id = ?1",
            params![id, title],
        )?;
        found(changed)
    }

    /// Delete a chat and its messages.
    pub fn delete_conversation(&self, id: String) -> Result<(), RainError> {
        let changed = self
            .db()
            .execute("DELETE FROM conversation WHERE id = ?1", params![id])?;
        found(changed)
    }

    pub fn messages(&self, conversation_id: String) -> Result<Vec<Message>, RainError> {
        let db = self.db();
        exists(&db, &conversation_id)?;
        let mut stmt = db.prepare_cached(
            "SELECT id, conversation_id, role, text, model, created_at FROM message
              WHERE conversation_id = ?1 ORDER BY rowid",
        )?;
        let rows = stmt.query_map(params![conversation_id], read_message)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Send a message and wait for the reply, which streams to `listener` as
    /// it is written. Both are saved. If the reply is stopped part way, what
    /// arrived is kept. `local_model` is only used for [`Provider::OnDevice`].
    pub fn send_message(
        &self,
        conversation_id: String,
        text: String,
        choice: ModelChoice,
        listener: Arc<dyn ReplyListener>,
        local_model: Option<Arc<dyn LocalModel>>,
    ) -> Result<Message, RainError> {
        let text = not_blank(&text, "A message")?;
        let wire = wire_for(&choice)?;
        let model_name = model_name(&choice);
        self.cancel.store(false, Ordering::Relaxed);

        // Save the person's message and read what the model needs, then let
        // go of the database before the network call.
        let (instructions, turns) = {
            let mut db = self.db();
            let tx = db.transaction()?;
            exists(&tx, &conversation_id)?;
            let at = now();
            tx.execute(
                "INSERT INTO message (id, conversation_id, role, text, created_at)
                 VALUES (?1, ?2, 'user', ?3, ?4)",
                params![new_id(), conversation_id, text, at],
            )?;
            // The first message names the chat.
            tx.execute(
                "UPDATE conversation SET updated_at = ?2,
                        title = CASE WHEN title = ?4 THEN ?3 ELSE title END
                  WHERE id = ?1",
                params![conversation_id, at, title_from(&text), NEW_CHAT],
            )?;
            let instructions = instructions(&tx)?;
            let turns = recent_turns(&tx, &conversation_id)?;
            tx.commit()?;
            (instructions, turns)
        };

        let relay = Arc::new(Relay {
            inner: listener,
            cancel: self.cancel.clone(),
        });
        let reply = match wire {
            Some(wire) => {
                let mut request = Request::new(turns).with_system(instructions);
                request.model = model_name.clone();
                request.max_tokens = 8_000;
                model::call(&self.http, &wire, &request, &mut |piece| {
                    relay.on_text(piece.to_owned())
                })?
            }
            None if choice.provider == Provider::OnDevice => {
                let local = local_model
                    .filter(|m| m.is_available())
                    .ok_or(RainError::NoLocalModel)?;
                let chat_turns = turns
                    .iter()
                    .map(|t| ChatTurn {
                        role: if t.role == TurnRole::Assistant {
                            Role::Assistant
                        } else {
                            Role::User
                        },
                        text: t.text.clone(),
                    })
                    .collect();
                let text = local.generate(instructions, chat_turns, relay.clone())?;
                model::Reply {
                    cancelled: self.cancel.load(Ordering::Relaxed),
                    text,
                    usage: Default::default(),
                    stop: rain_llm::StopReason::EndTurn,
                }
            }
            None => model::echo(&text, &mut |piece| relay.on_text(piece.to_owned())),
        };

        if reply.text.trim().is_empty() {
            return Err(RainError::Model {
                message: if reply.cancelled {
                    "The reply was stopped before it started.".into()
                } else {
                    "The model sent an empty reply.".into()
                },
            });
        }

        let at = now();
        let message = Message {
            id: new_id(),
            conversation_id: conversation_id.clone(),
            role: Role::Assistant,
            text: reply.text,
            model: Some(model_name.clone()),
            created_at: at,
        };
        let cost = match choice.provider {
            Provider::Echo | Provider::OnDevice => Some(0),
            _ => self.prices.cost_micro_usd(&model_name, &reply.usage),
        };
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO message (id, conversation_id, role, text, model, created_at)
             VALUES (?1, ?2, 'assistant', ?3, ?4, ?5)",
            params![message.id, conversation_id, message.text, message.model, at],
        )?;
        tx.execute(
            "UPDATE conversation SET updated_at = ?2 WHERE id = ?1",
            params![conversation_id, at],
        )?;
        if choice.provider != Provider::Echo {
            tx.execute(
                "INSERT INTO usage (conversation_id, provider, model, input, cached_input,
                                    cache_write, output, cost_micro_usd, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    conversation_id,
                    choice.provider.name(),
                    model_name,
                    reply.usage.input as i64,
                    reply.usage.cached_input as i64,
                    reply.usage.cache_write as i64,
                    reply.usage.output as i64,
                    cost.map(|c| c as i64),
                    at
                ],
            )?;
        }
        tx.commit()?;
        Ok(message)
    }

    /// Stop the reply being written now, if any. What arrived is kept.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    // --- Memory -------------------------------------------------------------

    /// Notes, newest first.
    pub fn memory_notes(&self) -> Result<Vec<MemoryNote>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT id, text, created_at, updated_at FROM memory ORDER BY updated_at DESC, n DESC",
        )?;
        let rows = stmt.query_map([], read_note)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_memory(&self, text: String) -> Result<MemoryNote, RainError> {
        let text = not_blank(&text, "A note")?;
        let at = now();
        let note = MemoryNote {
            id: new_id(),
            text,
            created_at: at,
            updated_at: at,
        };
        self.db().execute(
            "INSERT INTO memory (id, text, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![note.id, note.text, at],
        )?;
        Ok(note)
    }

    pub fn update_memory(&self, id: String, text: String) -> Result<(), RainError> {
        let text = not_blank(&text, "A note")?;
        let changed = self.db().execute(
            "UPDATE memory SET text = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, text, now()],
        )?;
        found(changed)
    }

    pub fn delete_memory(&self, id: String) -> Result<(), RainError> {
        let changed = self
            .db()
            .execute("DELETE FROM memory WHERE id = ?1", params![id])?;
        found(changed)
    }

    /// Notes that match any word of `query` (or a word starting with it),
    /// best match first.
    pub fn search_memory(&self, query: String) -> Result<Vec<MemoryNote>, RainError> {
        let Some(fts) = fts_query(&query) else {
            return Ok(Vec::new());
        };
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT m.id, m.text, m.created_at, m.updated_at
               FROM memory_search s JOIN memory m ON m.n = s.rowid
              WHERE memory_search MATCH ?1
              ORDER BY bm25(memory_search) LIMIT 50",
        )?;
        let rows = stmt.query_map(params![fts], read_note)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // --- Routines -----------------------------------------------------------

    pub fn routines(&self) -> Result<Vec<Routine>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(&format!("{ROUTINE_SELECT} ORDER BY created_at, id"))?;
        let rows = stmt.query_map([], read_routine)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A routine sends `prompt` to RAIN every `every_minutes` (15 at least).
    /// Its first run is one interval from now.
    pub fn add_routine(
        &self,
        title: String,
        prompt: String,
        every_minutes: u32,
    ) -> Result<Routine, RainError> {
        let title = not_blank(&title, "A routine name")?;
        let prompt = not_blank(&prompt, "What the routine asks")?;
        check_interval(every_minutes)?;
        let at = now();
        let routine = Routine {
            id: new_id(),
            title,
            prompt,
            every_minutes,
            enabled: true,
            conversation_id: None,
            last_run_at: None,
            next_run_at: at + i64::from(every_minutes) * 60,
        };
        self.db().execute(
            "INSERT INTO routine (id, title, prompt, every_minutes, next_run_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                routine.id,
                routine.title,
                routine.prompt,
                every_minutes,
                routine.next_run_at,
                at
            ],
        )?;
        Ok(routine)
    }

    pub fn update_routine(
        &self,
        id: String,
        title: String,
        prompt: String,
        every_minutes: u32,
        enabled: bool,
    ) -> Result<(), RainError> {
        let title = not_blank(&title, "A routine name")?;
        let prompt = not_blank(&prompt, "What the routine asks")?;
        check_interval(every_minutes)?;
        let changed = self.db().execute(
            "UPDATE routine SET title = ?2, prompt = ?3, every_minutes = ?4, enabled = ?5,
                    next_run_at = coalesce(last_run_at, created_at) + ?4 * 60
              WHERE id = ?1",
            params![id, title, prompt, every_minutes, enabled],
        )?;
        found(changed)
    }

    pub fn delete_routine(&self, id: String) -> Result<(), RainError> {
        let changed = self
            .db()
            .execute("DELETE FROM routine WHERE id = ?1", params![id])?;
        found(changed)
    }

    /// Routines switched on whose time has come, at `now` (Unix seconds).
    pub fn due_routines(&self, now: i64) -> Result<Vec<Routine>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(&format!(
            "{ROUTINE_SELECT} WHERE enabled = 1 AND next_run_at <= ?1 ORDER BY next_run_at"
        ))?;
        let rows = stmt.query_map(params![now], read_routine)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Run a routine now: its prompt goes to its own chat, made on the first
    /// run, and its next run moves one interval on.
    pub fn run_routine(
        &self,
        id: String,
        choice: ModelChoice,
        listener: Arc<dyn ReplyListener>,
        local_model: Option<Arc<dyn LocalModel>>,
    ) -> Result<Message, RainError> {
        let routine = self.db().query_row(
            &format!("{ROUTINE_SELECT} WHERE id = ?1"),
            params![id],
            read_routine,
        )?;
        let existing = routine
            .conversation_id
            .clone()
            .filter(|cid| exists(&self.db(), cid).is_ok());
        let conversation_id = match existing {
            Some(cid) => cid,
            None => {
                let conversation = self.create_conversation()?;
                let db = self.db();
                db.execute(
                    "UPDATE conversation SET title = ?2 WHERE id = ?1",
                    params![conversation.id, routine.title],
                )?;
                db.execute(
                    "UPDATE routine SET conversation_id = ?2 WHERE id = ?1",
                    params![routine.id, conversation.id],
                )?;
                conversation.id
            }
        };
        // Move the schedule first, so a failed run doesn't retry in a loop.
        self.db().execute(
            "UPDATE routine SET last_run_at = ?2, next_run_at = ?2 + every_minutes * 60 WHERE id = ?1",
            params![routine.id, now()],
        )?;
        self.send_message(
            conversation_id,
            routine.prompt,
            choice,
            listener,
            local_model,
        )
    }

    // --- Usage and settings -------------------------------------------------

    /// Model calls since `since` (Unix seconds).
    pub fn usage_since(&self, since: i64) -> Result<UsageTotals, RainError> {
        let totals = self.db().query_row(
            "SELECT count(*), coalesce(sum(input + cached_input + cache_write), 0),
                    coalesce(sum(output), 0), coalesce(sum(cost_micro_usd), 0),
                    count(*) - count(cost_micro_usd)
               FROM usage WHERE created_at >= ?1",
            params![since],
            |r| {
                Ok(UsageTotals {
                    calls: r.get::<_, i64>(0)? as u64,
                    input_tokens: r.get::<_, i64>(1)? as u64,
                    output_tokens: r.get::<_, i64>(2)? as u64,
                    cost_micro_usd: r.get::<_, i64>(3)? as u64,
                    unpriced_calls: r.get::<_, i64>(4)? as u64,
                })
            },
        )?;
        Ok(totals)
    }

    /// A saved preference. Never use this for keys or passwords.
    pub fn setting(&self, key: String) -> Result<Option<String>, RainError> {
        Ok(self
            .db()
            .query_row(
                "SELECT value FROM setting WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: String, value: String) -> Result<(), RainError> {
        if looks_secret(&key) {
            return Err(RainError::InvalidInput {
                message: "Keys belong in the phone's secure store, not in settings.".into(),
            });
        }
        self.db().execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// The instructions the model gets, as they would be sent now, so the
    /// person can see in Settings what the model is told.
    pub fn current_instructions(&self) -> Result<String, RainError> {
        Ok(instructions(&self.db())?)
    }
}

impl RainCore {
    fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection usable: every
        // write runs in a transaction, which rolled back.
        self.db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The version of the core, for the About screen.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const NEW_CHAT: &str = "New chat";

const ROUTINE_SELECT: &str = "SELECT id, title, prompt, every_minutes, enabled, conversation_id,
        last_run_at, next_run_at FROM routine";

fn found(changed: usize) -> Result<(), RainError> {
    if changed == 0 {
        Err(RainError::NotFound)
    } else {
        Ok(())
    }
}

fn exists(db: &Connection, conversation_id: &str) -> Result<(), RainError> {
    db.query_row(
        "SELECT 1 FROM conversation WHERE id = ?1",
        params![conversation_id],
        |_| Ok(()),
    )?;
    Ok(())
}

fn check_interval(every_minutes: u32) -> Result<(), RainError> {
    if every_minutes < MIN_ROUTINE_MINUTES {
        return Err(RainError::InvalidInput {
            message: format!("A routine can run every {MIN_ROUTINE_MINUTES} minutes at most."),
        });
    }
    Ok(())
}

fn looks_secret(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    ["key", "token", "secret", "password"]
        .iter()
        .any(|word| key.contains(word))
}

fn read_message(r: &rusqlite::Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        role: Role::parse(&r.get::<_, String>(2)?),
        text: r.get(3)?,
        model: r.get(4)?,
        created_at: r.get(5)?,
    })
}

fn read_note(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryNote> {
    Ok(MemoryNote {
        id: r.get(0)?,
        text: r.get(1)?,
        created_at: r.get(2)?,
        updated_at: r.get(3)?,
    })
}

fn read_routine(r: &rusqlite::Row<'_>) -> rusqlite::Result<Routine> {
    Ok(Routine {
        id: r.get(0)?,
        title: r.get(1)?,
        prompt: r.get(2)?,
        every_minutes: r.get(3)?,
        enabled: r.get(4)?,
        conversation_id: r.get(5)?,
        last_run_at: r.get(6)?,
        next_run_at: r.get(7)?,
    })
}

/// The instructions plus the newest memory notes. They change only when
/// the notes do, so providers that cache the prompt prefix keep hitting it.
fn instructions(db: &Connection) -> rusqlite::Result<String> {
    let mut stmt =
        db.prepare_cached("SELECT text FROM memory ORDER BY updated_at DESC, n DESC LIMIT ?1")?;
    let notes = stmt
        .query_map(params![MEMORY_NOTES as i64], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut text = INSTRUCTIONS.to_owned();
    if !notes.is_empty() {
        text.push_str("\n\nThings this person asked you to remember:");
        let mut used = 0;
        for note in notes {
            used += note.len();
            if used > MEMORY_CHARS {
                break;
            }
            text.push_str("\n- ");
            text.push_str(&note.replace('\n', " "));
        }
    }
    Ok(text)
}

/// The newest messages of a chat as model turns, oldest first. The list
/// starts with the person and never has two turns from the same side in a
/// row (a failed reply can leave two of theirs together; they are joined).
fn recent_turns(db: &Connection, conversation_id: &str) -> rusqlite::Result<Vec<Turn>> {
    let mut stmt = db.prepare_cached(
        "SELECT role, text FROM message WHERE conversation_id = ?1 ORDER BY rowid DESC LIMIT ?2",
    )?;
    let mut rows = stmt
        .query_map(params![conversation_id, CONTEXT_MESSAGES as i64], |r| {
            Ok((Role::parse(&r.get::<_, String>(0)?), r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.reverse();
    let mut turns: Vec<Turn> = Vec::with_capacity(rows.len());
    for (role, text) in rows {
        if turns.is_empty() && role == Role::Assistant {
            continue;
        }
        match turns.last_mut() {
            Some(last) if (last.role == TurnRole::Assistant) == (role == Role::Assistant) => {
                last.text.push_str("\n\n");
                last.text.push_str(&text);
            }
            _ => turns.push(match role {
                Role::User => Turn::user(text),
                Role::Assistant => Turn::assistant(text),
            }),
        }
    }
    Ok(turns)
}

fn model_name(choice: &ModelChoice) -> String {
    let model = choice.model.trim();
    if !model.is_empty() {
        return model.to_owned();
    }
    match choice.provider {
        Provider::Echo => "echo".into(),
        Provider::OnDevice => "on-device".into(),
        Provider::Anthropic => "claude-haiku-5-5".into(),
        Provider::OpenAi | Provider::Gemini => String::new(),
    }
}

fn wire_for(choice: &ModelChoice) -> Result<Option<model::Wire>, RainError> {
    let clean = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let key = clean(&choice.api_key);
    let base = clean(&choice.base_url);
    let need_key = |name: &str| RainError::InvalidInput {
        message: format!("Add your {name} key in Settings first."),
    };
    if let Some(url) = &base
        && !(url.starts_with("https://") || url.starts_with("http://"))
    {
        return Err(RainError::InvalidInput {
            message: "The server address must start with https://".into(),
        });
    }
    if matches!(choice.provider, Provider::OpenAi | Provider::Gemini)
        && choice.model.trim().is_empty()
    {
        return Err(RainError::InvalidInput {
            message: "Pick a model name in Settings first.".into(),
        });
    }
    Ok(match choice.provider {
        Provider::Echo | Provider::OnDevice => None,
        Provider::Anthropic => Some(model::Wire::Anthropic {
            base_url: base.unwrap_or_else(|| rain_llm::anthropic::DEFAULT_BASE_URL.into()),
            key: key.ok_or_else(|| need_key("Anthropic"))?,
        }),
        Provider::OpenAi => {
            // A server of their own (say, on the home network) may need no key.
            let base_url = base.unwrap_or_else(|| rain_llm::openai::OPENAI_BASE_URL.into());
            if key.is_none() && base_url == rain_llm::openai::OPENAI_BASE_URL {
                return Err(need_key("OpenAI"));
            }
            Some(model::Wire::OpenAi { base_url, key })
        }
        Provider::Gemini => Some(model::Wire::OpenAi {
            base_url: base.unwrap_or_else(|| rain_llm::openai::GEMINI_BASE_URL.into()),
            key: Some(key.ok_or_else(|| need_key("Gemini"))?),
        }),
    })
}

/// Turns free text into an FTS5 query that matches any of its words (or
/// words starting with them), each quoted so nothing reads as query syntax.
fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(20)
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_come_from_the_first_line_and_stay_short() {
        assert_eq!(title_from("\n  Plan the trip  \nmore"), "Plan the trip");
        let title = title_from(&"a".repeat(80));
        assert_eq!(title.chars().count(), 60);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn search_text_is_quoted_word_by_word() {
        assert_eq!(
            fts_query("tea, \"or\" NEAR(x"),
            Some("\"tea\"* OR \"or\"* OR \"NEAR\"* OR \"x\"*".into())
        );
        assert_eq!(fts_query("  !!  "), None);
    }

    #[test]
    fn keys_never_show_in_debug_output() {
        let choice = ModelChoice {
            provider: Provider::Anthropic,
            model: String::new(),
            api_key: Some("sk-ant-secret".into()),
            base_url: None,
        };
        assert!(!format!("{choice:?}").contains("sk-ant-secret"));
    }

    #[test]
    fn settings_refuse_anything_that_looks_like_a_key() {
        assert!(looks_secret("anthropic_api_KEY"));
        assert!(looks_secret("token"));
        assert!(!looks_secret("model"));
    }
}
