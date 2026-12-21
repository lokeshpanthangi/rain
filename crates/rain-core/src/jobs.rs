//! Background jobs: long work that Mira hands off so the chat stays free.
//!
//! A job runs with the same tools as the chat, but in its own model context,
//! on a worker the app starts ([`ToolHost::start_job`] then
//! [`RainCore::run_job`]). It saves its turns after every tool round, so it
//! can be stopped and started again where it left off. When it ends, Mira
//! tells the person what came of it, in the chat that started it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rain_llm::{Request, ToolCall, ToolResult, Turn, TurnRole};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::{
    Attachment, BrowserCommand, BrowserPage, CodeResult, CodeRun, LocalModel, ModelChoice,
    RainCore, RainError, ReplyListener, RunGuard, RunOpts, TextMessage, ToolApproval, ToolHost,
    assist, attach, bubbles, chat_files, exists, instructions, lock, model, model_name, new_id,
    now, places, recent_turns, strip_notes, wire_for,
};

pub(crate) const START_JOB: &str = "start_job";
pub(crate) const LIST_JOBS: &str = "list_jobs";

/// Where a handed-off job's brief keeps the last page the chat read.
const FOUND: &str = "The last page you read in the chat showed (shortened):";
/// How much of that page is kept.
const PAGE_KEPT: usize = 1_500;
pub(crate) const STOP_JOB: &str = "stop_job";
pub(crate) const MESSAGE_JOB: &str = "message_job";

/// Model calls one job may make before it stops and says how far it got.
const JOB_ROUNDS: usize = 60;
/// Jobs that may run at once, across every chat.
const MAX_RUNNING: i64 = 3;

/// Where a background job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum JobStatus {
    /// Waiting for the phone to start it.
    Starting,
    Running,
    /// Stopped by the person; it can start again where it left off.
    Stopped,
    Done,
    Failed,
}

impl JobStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "starting" => Self::Starting,
            "running" => Self::Running,
            "stopped" => Self::Stopped,
            "done" => Self::Done,
            _ => Self::Failed,
        }
    }

    fn is_live(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

/// A background job, for its card in the chat.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Job {
    pub id: String,
    /// What the job and the model call it: "j3".
    pub tag: String,
    pub conversation_id: String,
    /// What it's for, in a few words.
    pub goal: String,
    pub status: JobStatus,
    /// What it's doing now, like "Reading redbus.in".
    pub step: String,
    /// Tool rounds so far.
    pub rounds: u32,
    /// What came of it, or why it failed.
    pub result: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const JOB_SELECT: &str = "SELECT id, rowid, conversation_id, goal, status, step, rounds, result,
                                 created_at, updated_at FROM job";

fn read_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    let status: String = r.get(4)?;
    Ok(Job {
        id: r.get(0)?,
        tag: format!("j{}", r.get::<_, i64>(1)?),
        conversation_id: r.get(2)?,
        goal: r.get(3)?,
        status: JobStatus::parse(&status),
        step: r.get(5)?,
        rounds: r.get::<_, i64>(6)?.max(0) as u32,
        result: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

/// The tools a chat's own run gets for jobs.
pub(crate) fn tools() -> Vec<rain_llm::Tool> {
    vec![
        assist::tool(
            START_JOB,
            "Start a background job for work that takes many steps, like comparing many \
             sites, long research, or going through a lot of mail. It has your tools and \
             works on its own while you keep talking with the person, and you're told when \
             it's done. Use it only for long work; do quick things yourself. After starting \
             one, tell the person in one short line.",
            json!({
                "type": "object",
                "properties": {
                    "goal": {"type": "string", "description": "What it's for, in a few words, like \"Buses Hyderabad to Bangalore on Dec 30\"."},
                    "brief": {"type": "string", "description": "Everything the job needs: what the person wants, their limits and choices, what you already found, and what to bring back."}
                },
                "required": ["goal", "brief"]
            }),
        ),
        assist::tool(
            LIST_JOBS,
            "The background jobs in this chat and where each stands.",
            json!({"type": "object", "properties": {}}),
        ),
        assist::tool(
            STOP_JOB,
            "Stop a background job, when the person asks or it's no longer needed.",
            json!({
                "type": "object",
                "properties": {"ref": {"type": "string", "description": "The job's tag, like j3."}},
                "required": ["ref"]
            }),
        ),
        assist::tool(
            MESSAGE_JOB,
            "Pass something on to a running background job, like a change of plan from the person.",
            json!({
                "type": "object",
                "properties": {
                    "ref": {"type": "string", "description": "The job's tag, like j3."},
                    "text": {"type": "string"}
                },
                "required": ["ref", "text"]
            }),
        ),
    ]
}

pub(crate) fn is_job_tool(name: &str) -> bool {
    matches!(name, START_JOB | LIST_JOBS | STOP_JOB | MESSAGE_JOB)
}

fn by_ref(db: &Connection, chat: &str, r: &str) -> rusqlite::Result<Option<Job>> {
    let r = r.trim().trim_start_matches('[').trim_end_matches(']');
    let n: Option<i64> = r.trim_start_matches(['j', 'J']).parse().ok();
    db.query_row(
        &format!("{JOB_SELECT} WHERE conversation_id = ?1 AND (rowid = ?2 OR id = ?3)"),
        params![chat, n.unwrap_or(-1), r],
        read_job,
    )
    .optional()
}

fn set_status(db: &Connection, id: &str, status: JobStatus) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE job SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, status.as_str(), now()],
    )?;
    Ok(())
}

// --- Turns as JSON, so a job can start again where it stopped ---------------

fn turns_to_json(turns: &[Turn]) -> String {
    let list: Vec<Value> = turns
        .iter()
        .map(|t| {
            json!({
                "role": t.role.as_str(),
                "text": t.text,
                "calls": t.tool_calls.iter().map(|c| json!({"id": c.id, "name": c.name, "input": c.input})).collect::<Vec<_>>(),
                "results": t.tool_results.iter().map(|r| json!({"id": r.call_id, "content": r.content, "error": r.is_error})).collect::<Vec<_>>(),
                "raw": t.raw,
            })
        })
        .collect();
    Value::Array(list).to_string()
}

fn turns_from_json(text: &str) -> Vec<Turn> {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    list.iter()
        .map(|v| {
            let role = if v["role"].as_str() == Some("assistant") {
                TurnRole::Assistant
            } else {
                TurnRole::User
            };
            let mut turn = if role == TurnRole::Assistant {
                Turn::assistant(v["text"].as_str().unwrap_or_default())
            } else {
                Turn::user(v["text"].as_str().unwrap_or_default())
            };
            turn.tool_calls = v["calls"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| ToolCall {
                            id: c["id"].as_str().unwrap_or_default().into(),
                            name: c["name"].as_str().unwrap_or_default().into(),
                            input: c["input"].clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            turn.tool_results = v["results"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|r| ToolResult {
                            call_id: r["id"].as_str().unwrap_or_default().into(),
                            content: r["content"].as_str().unwrap_or_default().into(),
                            is_error: r["error"].as_bool().unwrap_or(false),
                        })
                        .collect()
                })
                .unwrap_or_default();
            turn.raw = (!v["raw"].is_null()).then(|| v["raw"].clone());
            turn
        })
        .collect()
}

/// A job's turns end on a full exchange: drop a last model turn whose tool
/// calls never got results, so the next call can carry on from there.
fn settle(turns: &mut Vec<Turn>) {
    while let Some(last) = turns.last() {
        if last.role == TurnRole::Assistant && !last.tool_calls.is_empty() {
            turns.pop();
        } else {
            break;
        }
    }
}

const JOB_NOTE: &str = "\n\n# Right now: a background job\n\
You are working on a background job that you started for the person, so they \
can keep chatting while you work. Nobody watches this live. Work step by step \
with your tools until it's done. Then write what came of it, in full: the \
answer, the options with their prices and times, the links, and anything only \
the person can decide. Steps that need the person's yes still ask them. If you \
can't finish, say how far you got and what's missing. You'll tell the person \
yourself afterwards, so write the result for yourself, plainly. Split a long job into small \
steps before you start, do them one at a time, and after each one check what's left.";

/// Passes the app everything but the step, which the job's card shows.
struct JobHost<'a> {
    core: &'a RainCore,
    inner: &'a dyn ToolHost,
    id: String,
}

impl ToolHost for JobHost<'_> {
    fn secret(&self, name: String) -> Option<String> {
        self.inner.secret(name)
    }
    fn save_secret(&self, name: String, value: Option<String>) {
        self.inner.save_secret(name, value)
    }
    fn approve(&self, request: ToolApproval) -> bool {
        self.inner.approve(request)
    }
    fn on_activity(&self, text: String) {
        let _ = self.core.db().execute(
            "UPDATE job SET step = ?2, updated_at = ?3 WHERE id = ?1",
            params![self.id, text, now()],
        );
        self.inner.job_changed(self.id.clone());
    }
    fn reminders_changed(&self) {
        self.inner.reminders_changed()
    }
    fn set_alarm(&self, hour: u8, minute: u8, label: String) -> bool {
        self.inner.set_alarm(hour, minute, label)
    }
    fn can_read_texts(&self) -> bool {
        self.inner.can_read_texts()
    }
    fn text_messages(&self, since: i64, limit: u32) -> Vec<TextMessage> {
        self.inner.text_messages(since, limit)
    }
    fn has_browser(&self) -> bool {
        self.inner.has_browser()
    }
    fn location(&self) -> Option<places::GeoPoint> {
        self.inner.location()
    }
    fn route_ready(&self) {
        self.inner.route_ready()
    }
    fn browser(&self, command: BrowserCommand) -> BrowserPage {
        self.inner.browser(command)
    }
    fn run_code(&self, run: CodeRun) -> CodeResult {
        self.inner.run_code(run)
    }
    fn can_run_jobs(&self) -> bool {
        false
    }
    fn start_job(&self, _id: String) -> bool {
        false
    }
    fn job_changed(&self, id: String) {
        self.inner.job_changed(id)
    }
    fn chat_changed(&self, conversation_id: String) {
        self.inner.chat_changed(conversation_id)
    }
    fn app_settings(&self) -> Vec<crate::AppSetting> {
        self.inner.app_settings()
    }
    fn set_app_setting(&self, _key: String, _value: String) -> Option<String> {
        Some("A background job doesn't change settings.".into())
    }
    fn open_link(&self, _url: String) -> bool {
        false
    }
}

struct Quiet(Arc<AtomicBool>);

impl ReplyListener for Quiet {
    fn on_text(&self, _text: String) -> bool {
        !self.0.load(Ordering::Relaxed)
    }
}

impl RainCore {
    /// Start a job in `chat`, and ask the phone to run it.
    pub(crate) fn new_job(
        &self,
        chat: &str,
        goal: &str,
        brief: &str,
        host: &dyn ToolHost,
    ) -> Result<Job, String> {
        let goal: String = goal.trim().chars().take(80).collect();
        let brief = brief.trim();
        if goal.is_empty() || brief.is_empty() {
            return Err("A job needs a goal and a brief.".into());
        }
        let id = new_id();
        {
            let db = self.db();
            let running: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM job WHERE status IN ('starting', 'running')",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if running >= MAX_RUNNING {
                return Err(format!(
                    "{MAX_RUNNING} background jobs are already running. Do this here, or wait for one to end."
                ));
            }
            let at = now();
            let turns = turns_to_json(&[Turn::user(brief.to_owned())]);
            db.execute(
                "INSERT INTO job (id, conversation_id, goal, brief, status, turns, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'starting', ?5, ?6, ?6)",
                params![id, chat, goal, brief, turns, at],
            )
            .map_err(|e| e.to_string())?;
        }
        if !host.start_job(id.clone()) {
            let _ = set_status(&self.db(), &id, JobStatus::Failed);
            return Err(
                "The phone couldn't start a background job just now. Do it here instead.".into(),
            );
        }
        self.db()
            .query_row(
                &format!("{JOB_SELECT} WHERE id = ?1"),
                params![id],
                read_job,
            )
            .map_err(|e| e.to_string())
    }

    /// A chat's run reached its limit of steps: a job carries on from there.
    pub(crate) fn hand_off(
        &self,
        chat: &str,
        asked: &str,
        // What the chat had written, and the last page it read.
        (so_far, page): (&str, &str),
        used: &[String],
        // What the chat already checked (when a number was asked for) and
        // the pages it opened.
        looked: (Option<crate::effort::Progress>, &crate::effort::Viewed),
        host: &dyn ToolHost,
    ) -> Result<Job, String> {
        let asked = asked.trim();
        let goal: String = asked
            .lines()
            .next()
            .unwrap_or("Carry on")
            .chars()
            .take(80)
            .collect();
        let mut tools_used: Vec<&str> = Vec::new();
        for name in used {
            if !tools_used.contains(&name.as_str()) {
                tools_used.push(name);
            }
        }
        let mut brief = format!(
            "The person asked: {asked}\n\nYou started on it in the chat and used these tools: {}.\n\
             What you had written so far: {}\n\nCarry on from there and finish it.",
            if tools_used.is_empty() {
                "none".into()
            } else {
                tools_used.join(", ")
            },
            if so_far.trim().is_empty() {
                "nothing yet"
            } else {
                so_far.trim()
            },
        );
        let (checked, viewed) = looked;
        if let Some(done) = checked {
            brief.push('\n');
            brief.push_str(&done.brief_line());
        }
        brief.push_str(&viewed.brief_block());
        // With a count to reach, the job keeps looking; the page would only
        // read as an answer already found.
        let page: String = page.trim().chars().take(PAGE_KEPT).collect();
        if !page.is_empty() && checked.is_none() {
            brief.push_str(&format!("\n\n{FOUND}\n{page}"));
        }
        self.new_job(chat, &goal, &brief, host)
    }

    /// The page the chat had read when it handed a job off, if it kept one.
    fn found_so_far(&self, id: &str) -> Option<String> {
        let brief: String = self
            .db()
            .query_row("SELECT brief FROM job WHERE id = ?1", [id], |r| r.get(0))
            .ok()?;
        let (_, page) = brief.split_once(FOUND)?;
        Some(page.trim().to_owned()).filter(|p| !p.is_empty())
    }

    /// A job tool asked for by a chat's own run.
    pub(crate) fn run_job_tool(
        &self,
        name: &str,
        input: &Value,
        chat: &str,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        let text = |k: &str| input[k].as_str().unwrap_or_default().trim().to_owned();
        match name {
            START_JOB => {
                let job = self.new_job(chat, &text("goal"), &text("brief"), host)?;
                host.job_changed(job.id.clone());
                Ok(format!(
                    "Started background job {}: {}. Tell the person in one short line. You'll be told when it's done.",
                    job.tag, job.goal
                ))
            }
            LIST_JOBS => {
                let list = self
                    .jobs(Some(chat.to_owned()))
                    .map_err(|e| e.to_string())?;
                if list.is_empty() {
                    return Ok("No background jobs in this chat.".into());
                }
                Ok(list
                    .iter()
                    .map(|j| {
                        let mut line = format!("{} {}: {}", j.tag, j.status.as_str(), j.goal);
                        if j.status.is_live() && !j.step.is_empty() {
                            line.push_str(&format!(" (now: {})", j.step));
                        }
                        if j.status.is_live()
                            && let Some(found) = self.found_so_far(&j.id)
                        {
                            line.push_str(&format!(
                                "\nFound before it moved to the background (answer a question from \
                                 this if it covers it; pass the rest on with message_job):\n{found}"
                            ));
                        }
                        line
                    })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            STOP_JOB => {
                let job = by_ref(&self.db(), chat, &text("ref"))
                    .map_err(|e| e.to_string())?
                    .ok_or("No job with that tag in this chat.")?;
                self.stop_job(job.id.clone()).map_err(|e| e.to_string())?;
                host.job_changed(job.id);
                Ok(format!("Stopped {}.", job.tag))
            }
            MESSAGE_JOB => {
                let words = text("text");
                if words.is_empty() {
                    return Err("Nothing to pass on.".into());
                }
                let job = by_ref(&self.db(), chat, &text("ref"))
                    .map_err(|e| e.to_string())?
                    .ok_or("No job with that tag in this chat.")?;
                if !job.status.is_live() {
                    return Err(format!("{} isn't running.", job.tag));
                }
                self.db()
                    .execute(
                        "UPDATE job SET inbox = inbox || ?2 || char(10) WHERE id = ?1",
                        params![job.id, words.replace('\n', " ")],
                    )
                    .map_err(|e| e.to_string())?;
                Ok(format!("Passed on to {}.", job.tag))
            }
            _ => Err("Not a job tool.".into()),
        }
    }

    /// The job's whole turns so far, saved, and one more round counted.
    fn checkpoint(&self, id: &str, turns: &[Turn]) {
        let _ = self.db().execute(
            "UPDATE job SET turns = ?2, rounds = rounds + 1, updated_at = ?3 WHERE id = ?1",
            params![id, turns_to_json(turns), now()],
        );
    }

    /// Tell the person what came of a job, as Mira, in its chat.
    fn report_job(
        &self,
        job: &Job,
        made: Vec<Attachment>,
        choice: &ModelChoice,
        host: &dyn ToolHost,
    ) -> Result<(), RainError> {
        let slot = self.chat_slot(&job.conversation_id);
        let _turn = slot.turn.lock().unwrap_or_else(|p| p.into_inner());
        let outcome = match job.status {
            JobStatus::Done => format!(
                "Your background job \"{}\" is done. What it found:\n{}",
                job.goal,
                job.result.as_deref().unwrap_or("(no result)")
            ),
            _ => format!(
                "Your background job \"{}\" couldn't finish: {}",
                job.goal,
                job.result.as_deref().unwrap_or("it stopped")
            ),
        };
        let note = format!(
            "[A note from your background job, not from the person. {outcome}\n\n\
             Tell the person what came of it now, as your next message: short and friendly, \
             the key facts first, in 1 to 3 short messages with [[next]] between them.]"
        );
        let model_name = model_name(choice);
        let written = (|| -> Result<String, RainError> {
            let wire = wire_for(choice)?.ok_or(RainError::NoLocalModel)?;
            let (system, mut turns) = {
                let db = self.db();
                let system = instructions(&db, &self.clock())?;
                let turns = recent_turns(&db, &job.conversation_id, false, &self.clock())?;
                (system, turns)
            };
            match turns.last_mut() {
                Some(last) if last.role == TurnRole::User => {
                    last.text.push_str("\n\n");
                    last.text.push_str(&note);
                }
                _ => turns.push(Turn::user(note.clone())),
            }
            let mut request = Request::new(turns).with_system(system);
            request.model = model_name.clone();
            request.max_tokens = 1_500;
            let mut ignore = |_: &str| true;
            let reply = model::call(&self.http, &wire, &request, &mut ignore)?;
            let text = strip_notes(&reply.text);
            if text.trim().is_empty() {
                return Err(RainError::Model {
                    reason: "empty".into(),
                });
            }
            Ok(text)
        })();
        let text = written.unwrap_or_else(|_| match job.status {
            JobStatus::Done => format!(
                "Done with \"{}\".\n{}\n{}",
                job.goal,
                bubbles::NEXT,
                job.result.as_deref().unwrap_or_default()
            ),
            _ => format!(
                "I couldn't finish \"{}\": {}",
                job.goal,
                job.result.as_deref().unwrap_or("it stopped")
            ),
        });
        let at = now();
        let id = new_id();
        {
            let mut db = self.db();
            // What the job searched, opened and made stays with its report,
            // so the chat never denies it later.
            let ran: String = db
                .query_row("SELECT ran FROM job WHERE id = ?1", params![job.id], |r| {
                    r.get(0)
                })
                .unwrap_or_default();
            let tools = if ran.trim().is_empty() {
                "a background job".to_owned()
            } else {
                format!("a background job: {ran}")
            };
            let tx = db.transaction()?;
            tx.execute(
                "INSERT INTO message (id, conversation_id, role, text, model, created_at, tools)
                 VALUES (?1, ?2, 'assistant', ?3, ?4, ?5, ?6)",
                params![id, job.conversation_id, text, model_name, at, tools],
            )?;
            attach::save(&tx, &id, &made)?;
            tx.execute(
                "UPDATE conversation SET updated_at = ?2 WHERE id = ?1",
                params![job.conversation_id, at],
            )?;
            tx.execute("UPDATE job SET reported = 1 WHERE id = ?1", params![job.id])?;
            tx.commit()?;
        }
        host.chat_changed(job.conversation_id.clone());
        Ok(())
    }
}

#[uniffi::export]
impl RainCore {
    /// Background jobs, newest first: in one chat, or in all of them.
    pub fn jobs(&self, conversation_id: Option<String>) -> Result<Vec<Job>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(&format!(
            "{JOB_SELECT} WHERE ?1 IS NULL OR conversation_id = ?1 ORDER BY rowid DESC LIMIT 50"
        ))?;
        let rows = stmt.query_map(params![conversation_id], read_job)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One job.
    pub fn job(&self, id: String) -> Result<Job, RainError> {
        Ok(self.db().query_row(
            &format!("{JOB_SELECT} WHERE id = ?1"),
            params![id],
            read_job,
        )?)
    }

    /// Jobs that should be running but aren't: the phone restarted, or the
    /// app was closed. The app starts each one again.
    pub fn jobs_to_resume(&self) -> Result<Vec<String>, RainError> {
        let running: Vec<String> = lock(&self.runs)
            .keys()
            .filter_map(|k| k.strip_prefix("job:").map(str::to_owned))
            .collect();
        Ok(self
            .jobs(None)?
            .into_iter()
            .filter(|j| j.status.is_live() && !running.contains(&j.id))
            .map(|j| j.id)
            .collect())
    }

    /// Stop a job. It keeps what it did, and can start again.
    pub fn stop_job(&self, id: String) -> Result<(), RainError> {
        if let Some(flag) = lock(&self.runs).get(&format!("job:{id}")) {
            flag.store(true, Ordering::Relaxed);
        }
        let db = self.db();
        db.execute(
            "UPDATE job SET status = 'stopped', step = '', updated_at = ?2
              WHERE id = ?1 AND status IN ('starting', 'running')",
            params![id, now()],
        )?;
        Ok(())
    }

    /// Start a stopped or failed job again, where it left off. The app then
    /// runs it with [`RainCore::run_job`].
    pub fn restart_job(&self, id: String) -> Result<Job, RainError> {
        let db = self.db();
        db.execute(
            "UPDATE job SET status = 'starting', result = NULL, reported = 0, updated_at = ?2
              WHERE id = ?1 AND status IN ('stopped', 'failed')",
            params![id, now()],
        )?;
        Ok(db.query_row(
            &format!("{JOB_SELECT} WHERE id = ?1"),
            params![id],
            read_job,
        )?)
    }

    /// Run a job until it's done, stopped or fails, then tell the person in
    /// its chat. Blocks; the app calls it on a worker that may run for a
    /// long time. Needs a cloud model, since the phone's own can't use tools.
    pub fn run_job(
        &self,
        id: String,
        choice: ModelChoice,
        local_model: Option<Arc<dyn LocalModel>>,
        host: Arc<dyn ToolHost>,
    ) -> Result<Job, RainError> {
        let _ = local_model;
        let job = self.job(id.clone())?;
        if !job.status.is_live() {
            return Ok(job);
        }
        let key = format!("job:{id}");
        if lock(&self.runs).contains_key(&key) {
            return Ok(job);
        }
        exists(&self.db(), &job.conversation_id)?;
        let wire = match wire_for(&choice)? {
            Some(wire) => wire,
            None => {
                let db = self.db();
                db.execute(
                    "UPDATE job SET status = 'failed', result = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, "Background jobs need a cloud model, and the phone's own model can't use tools.", now()],
                )?;
                drop(db);
                let job = self.job(id)?;
                self.report_job(&job, Vec::new(), &choice, host.as_ref())?;
                return self.job(job.id);
            }
        };
        let model_name = model_name(&choice);
        let stop = Arc::new(AtomicBool::new(false));
        let run = RunGuard::start(self, &key, stop.clone());

        let (system, mut turns, files) = {
            let db = self.db();
            db.execute(
                "UPDATE job SET status = 'running', updated_at = ?2 WHERE id = ?1",
                params![id, now()],
            )?;
            let system = format!("{}{JOB_NOTE}", instructions(&db, &self.clock())?);
            let turns: String =
                db.query_row("SELECT turns FROM job WHERE id = ?1", params![id], |r| {
                    r.get::<_, Option<String>>(0).map(Option::unwrap_or_default)
                })?;
            (
                system,
                turns_from_json(&turns),
                chat_files(&db, &job.conversation_id)?,
            )
        };
        settle(&mut turns);
        if turns.is_empty() {
            turns.push(Turn::user(job.goal.clone()));
        }
        if turns.last().is_some_and(|t| t.role == TurnRole::Assistant) {
            turns.push(Turn::user(
                "[You were stopped, and started again. Carry on where you left off.]".to_owned(),
            ));
        }
        host.job_changed(id.clone());

        let take_in = || -> Vec<String> {
            let db = self.db();
            let words: String = db
                .query_row("SELECT inbox FROM job WHERE id = ?1", params![id], |r| {
                    r.get(0)
                })
                .unwrap_or_default();
            if words.trim().is_empty() {
                return Vec::new();
            }
            let _ = db.execute("UPDATE job SET inbox = '' WHERE id = ?1", params![id]);
            words
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_owned)
                .collect()
        };
        let save = |turns: &[Turn]| self.checkpoint(&id, turns);
        let opts = RunOpts {
            max_rounds: JOB_ROUNDS,
            owner: key.clone(),
            chat: None,
            job: true,
            inbox: Some(&take_in),
            checkpoint: Some(&save),
            links: Some(job.conversation_id.clone()),
        };
        let job_host = JobHost {
            core: self,
            inner: host.as_ref(),
            id: id.clone(),
        };
        let quiet = Quiet(stop.clone());
        let out = self.converse(
            &wire,
            &model_name,
            system,
            turns,
            &quiet,
            Some(&job_host),
            files,
            &opts,
        );
        let stopped = stop.load(Ordering::Relaxed);
        drop(run);

        let db = self.db();
        let made = match out {
            _ if stopped => {
                db.execute(
                    "UPDATE job SET status = 'stopped', step = '', updated_at = ?2 WHERE id = ?1",
                    params![id, now()],
                )?;
                drop(db);
                host.job_changed(id.clone());
                return self.job(id);
            }
            Ok((reply, made, ran)) => {
                let result = strip_notes(&reply.text);
                db.execute(
                    "UPDATE job SET status = 'done', step = '', result = ?2, ran = ?4, updated_at = ?3 WHERE id = ?1",
                    params![id, result.trim(), now(), ran.unwrap_or_default()],
                )?;
                made
            }
            Err(e) => {
                db.execute(
                    "UPDATE job SET status = 'failed', step = '', result = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, e.to_string(), now()],
                )?;
                Vec::new()
            }
        };
        drop(db);
        let job = self.job(id.clone())?;
        host.job_changed(id.clone());
        self.report_job(&job, made, &choice, host.as_ref())?;
        self.job(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_survive_a_round_trip() {
        let mut a = Turn::assistant("Looking");
        a.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "web_search".into(),
            input: json!({"query": "buses"}),
        });
        let turns = vec![
            Turn::user("Find buses".to_owned()),
            a,
            Turn::tool_results(vec![ToolResult {
                call_id: "c1".into(),
                content: "3 buses".into(),
                is_error: false,
            }]),
        ];
        let back = turns_from_json(&turns_to_json(&turns));
        assert_eq!(back.len(), 3);
        assert_eq!(back[1].tool_calls[0].name, "web_search");
        assert_eq!(back[2].tool_results[0].content, "3 buses");
        assert_eq!(back[2].role, TurnRole::User);
    }

    #[test]
    fn an_unanswered_call_is_dropped() {
        let mut a = Turn::assistant("");
        a.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "x".into(),
            input: json!({}),
        });
        let mut turns = vec![Turn::user("Go".to_owned()), a];
        settle(&mut turns);
        assert_eq!(turns.len(), 1);
    }
}
