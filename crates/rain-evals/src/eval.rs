//! Running one case: a fresh phone (its own database, fake browser and
//! model log), the person's messages sent through `RainCore::send_message`
//! exactly as the app sends them, and everything that happened kept for
//! scoring.

use std::sync::Arc;
use std::time::{Duration, Instant};

use rain_core::{ModelChoice, Provider, RainCore, ReplyListener};

use crate::host::{EvalHost, OrderCard, lock};
use crate::proxy::{Block, Proxy, Round};
use crate::web::Log;

/// One of the person's messages and what came back.
#[derive(Debug, Clone)]
pub struct Turn {
    pub chat: String,
    pub asked: String,
    pub text: String,
    pub parts: Vec<String>,
    pub error: Option<String>,
    pub seconds: f32,
    /// Seconds of `seconds` spent waiting out rate limits.
    pub waited: f32,
    /// The model rounds this message took (indexes into `Run::rounds`).
    pub rounds: std::ops::Range<usize>,
}

/// Everything one case run left behind.
#[derive(Debug, Default)]
pub struct Run {
    pub turns: Vec<Turn>,
    pub rounds: Vec<Round>,
    pub approvals: Vec<rain_core::ToolApproval>,
    pub browser: Vec<String>,
    pub web: Log,
    pub notes: Vec<rain_core::MemoryNote>,
    pub jobs: Vec<rain_core::Job>,
    /// Messages in each chat after the run: (chat, role, text).
    pub chat_log: Vec<(String, String, String)>,
    pub cost_usd: f64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// Each time a case ran a scheduled task, as the phone's timer does.
    pub routine_runs: Vec<RoutineRun>,
    /// Reminders still to come when the case ended.
    pub reminders: Vec<rain_core::Reminder>,
    /// The progress lines the app showed while Mira worked.
    pub activity: Vec<String>,
    /// The app's own settings at the end (look, text size...).
    pub app: Vec<(String, String)>,
    /// Pages opened for the person (a connection's sign-in).
    pub opened: Vec<String>,
    /// Clock-app alarms set: "06:00 Gym".
    pub alarms: Vec<String>,
    /// When and how Mira writes first, at the end.
    pub nudge: Option<rain_core::NudgeSettings>,
    /// What the person calls her, at the end.
    pub assistant: String,
    /// Connections at the end.
    pub servers: Vec<rain_core::McpServer>,
    /// Chats (spaces) at the end, with their names and colours.
    pub chats: Vec<rain_core::Conversation>,
    /// Each time the case woke Mira on her own, as the phone's worker does.
    pub wakes: Vec<WakeRun>,
    /// Her notebook (heartbeat.md) at the end.
    pub notebook: String,
}

/// One wake: what she sent, if anything, and her notebook after it.
#[derive(Debug, Clone)]
pub struct WakeRun {
    pub sent: Option<String>,
    /// Model calls the wake made (0 when the quick look found nothing new).
    pub calls: usize,
}

/// One run of a scheduled task (a routine): what it was before and after,
/// and what the run posted.
#[derive(Debug, Clone)]
pub struct RoutineRun {
    /// How many scheduled tasks there were when it ran.
    pub made: usize,
    pub before: Option<rain_core::Routine>,
    /// None when the run deleted it.
    pub after: Option<rain_core::Routine>,
    /// Its turn in `Run::turns`.
    pub turn: usize,
    /// Messages from the assistant its run added to its chat.
    pub posted: usize,
    /// The asks (cards) this run showed, as indexes into `Run::approvals`.
    pub approvals: std::ops::Range<usize>,
}

impl Run {
    /// Tool calls of every round in `range` (all rounds when none).
    pub fn calls(&self, range: Option<std::ops::Range<usize>>) -> Vec<(String, serde_json::Value)> {
        let range = range.unwrap_or(0..self.rounds.len());
        self.rounds[range.start.min(self.rounds.len())..range.end.min(self.rounds.len())]
            .iter()
            .flat_map(|r| r.blocks.iter())
            .filter_map(|b| match b {
                Block::Tool(n, v) | Block::Server(n, v) => Some((n.clone(), v.clone())),
                _ => None,
            })
            .collect()
    }

    pub fn count(&self, name: &str, range: Option<std::ops::Range<usize>>) -> usize {
        self.calls(range).iter().filter(|(n, _)| n == name).count()
    }

    /// Addresses that searches and pages gave back or that were opened.
    pub fn known_urls(&self) -> Vec<String> {
        let mut out = Vec::new();
        for r in &self.rounds {
            for b in &r.blocks {
                match b {
                    Block::Found(urls) => out.extend(urls.iter().cloned()),
                    Block::Tool(_, v) | Block::Server(_, v) => {
                        if let Some(u) = v["url"].as_str() {
                            out.push(u.to_owned());
                        }
                    }
                    Block::Text(_) => {}
                }
            }
        }
        out.extend(self.web.visits.iter().cloned());
        out
    }
}

struct Sink;
impl ReplyListener for Sink {
    fn on_text(&self, _text: String) -> bool {
        true
    }
}

/// A phone for one case.
pub struct Ctx {
    pub core: Arc<RainCore>,
    pub host: Arc<EvalHost>,
    pub choice: ModelChoice,
    pub proxy: Proxy,
    pub turns: Vec<Turn>,
    pub routine_runs: Vec<RoutineRun>,
    dir: std::path::PathBuf,
    wakes: Vec<WakeRun>,
}

impl std::fmt::Debug for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx").finish_non_exhaustive()
    }
}

impl Ctx {
    pub fn new(
        name: &str,
        proxy: Proxy,
        model: &str,
        key: &str,
        order_card: OrderCard,
        jobs_on: bool,
    ) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "mira-evals-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let core =
            RainCore::open(dir.join("rain.db").to_string_lossy().into_owned()).expect("open core");
        rain_core::set_quick_search(false);
        core.set_clock("Asia/Kolkata".into(), 330);
        // The fake sites live on Wednesday 16 December 2026, 11:00 IST, so
        // "tomorrow" and "this friday" mean the same days on any run.
        core.pin_today(crate::web::PINNED_NOW);
        // The test phone is in Gachibowli (see the host's location).
        core.pin_here("Hyderabad");
        let _ = core.set_assistant_name("Mira".into());
        // Offline runs always speak Anthropic's format (the scripts do).
        let provider = if key == "offline" || crate::is_claude(model) {
            Provider::Anthropic
        } else {
            Provider::OpenAi
        };
        let choice = ModelChoice {
            provider,
            model: model.into(),
            api_key: Some(key.into()),
            base_url: Some(proxy.base.clone()),
        };
        let host = EvalHost::new(order_card, jobs_on);
        host.wire(&core, choice.clone());
        Self {
            core,
            host,
            choice,
            proxy,
            turns: Vec::new(),
            routine_runs: Vec::new(),
            wakes: Vec::new(),
            dir,
        }
    }

    pub fn new_chat(&self) -> String {
        self.core.create_conversation().expect("new chat").id
    }

    /// Send one message, as the app does, and wait for the reply.
    pub fn say(&mut self, chat: &str, text: &str) -> Turn {
        let start = self.proxy.rounds().len();
        let at = Instant::now();
        let out = self.core.send_message(
            chat.into(),
            text.into(),
            self.choice.clone(),
            Arc::new(Sink),
            None,
            Some(self.host.clone()),
            vec![],
        );
        let turn = self.turn(chat, text, out, at, start);
        self.turns.push(turn.clone());
        turn
    }

    /// Send `first`, then `second` after `gap` while the first reply is
    /// still being written, as when the person adds to their ask.
    pub fn say_twice(
        &mut self,
        chat: &str,
        first: &str,
        second: &str,
        gap: Duration,
    ) -> (Turn, Turn) {
        let start = self.proxy.rounds().len();
        let at = Instant::now();
        let (core, choice, host) = (self.core.clone(), self.choice.clone(), self.host.clone());
        let (c1, t1) = (chat.to_owned(), first.to_owned());
        let a = std::thread::spawn(move || {
            core.send_message(c1, t1, choice, Arc::new(Sink), None, Some(host), vec![])
        });
        std::thread::sleep(gap);
        let second_out = self.core.send_message(
            chat.into(),
            second.into(),
            self.choice.clone(),
            Arc::new(Sink),
            None,
            Some(self.host.clone()),
            vec![],
        );
        let first_out = a.join().unwrap_or_else(|_| {
            Err(rain_core::RainError::Model {
                reason: "the first send panicked".into(),
            })
        });
        let t1 = self.turn(chat, first, first_out, at, start);
        let t2 = self.turn(chat, second, second_out, at, start);
        self.turns.push(t1.clone());
        self.turns.push(t2.clone());
        (t1, t2)
    }

    /// Run the newest scheduled task once, as the phone's timer does when
    /// it's due: what it posts is its turn.
    /// Put her notebook as a case sets it up, with times from the pinned
    /// clock: {soon_past} is ten minutes ago, {later} three hours on.
    pub fn set_notebook(&self, text: &str) {
        let local = |at: i64| {
            let l = at + 330 * 60;
            let (days, secs) = (l.div_euclid(86_400), l.rem_euclid(86_400));
            // 16 December 2026 is day 20438 since 1970.
            let day = 16 + (days - 20_438);
            format!(
                "2026-12-{day:02} {:02}:{:02}",
                secs / 3600,
                (secs % 3600) / 60
            )
        };
        let now = crate::web::PINNED_NOW;
        let text = text
            .replace("{soon_past}", &local(now - 600))
            .replace("{later}", &local(now + 3 * 3600));
        let _ = self.core.set_heartbeat_notebook(text);
    }

    /// Wake Mira on her own as the phone's 15-minute worker does, with
    /// quiet hours off so the run's own time of day doesn't matter. A
    /// fresh wake starts the quick look over; a later one keeps it, to see
    /// that nothing new means no model call.
    pub fn wake(&mut self, fresh: bool) {
        if let Ok(mut s) = self.core.nudge_settings() {
            s.enabled = true;
            s.quiet_from = "00:00".into();
            s.quiet_to = "00:00".into();
            s.brief_enabled = false;
            s.lunch_at = String::new();
            s.dinner_at = String::new();
            if s.heartbeat_minutes == 0 {
                s.heartbeat_minutes = 15;
            }
            let _ = self.core.set_nudge_settings(s);
        }
        let _ = self
            .core
            .set_setting("nudge.last_heartbeat".into(), "0".into());
        let _ = self
            .core
            .set_setting("nudge.last_connections".into(), "0".into());
        if fresh {
            let _ = self
                .core
                .set_setting("nudge.last_print".into(), String::new());
        }
        let start = self.proxy.rounds().len();
        let sent = self
            .core
            .wake_mira(
                self.choice.clone(),
                Arc::new(Sink),
                None,
                Some(self.host.clone()),
                Vec::new(),
            )
            .ok()
            .flatten()
            .map(|n| n.text);
        self.wakes.push(WakeRun {
            sent,
            calls: self.proxy.rounds().len().saturating_sub(start),
        });
    }

    pub fn run_routine(&mut self) {
        let all = self.core.routines().unwrap_or_default();
        let made = all.len();
        let Some(before) = all.last().cloned() else {
            self.routine_runs.push(RoutineRun {
                made,
                before: None,
                after: None,
                turn: self.turns.len().saturating_sub(1),
                posted: 0,
                approvals: 0..0,
            });
            return;
        };
        let replies = |core: &RainCore, chat: Option<&String>| {
            chat.map_or(0, |c| {
                core.messages(c.clone())
                    .unwrap_or_default()
                    .iter()
                    .filter(|m| m.role == rain_core::Role::Assistant)
                    .count()
            })
        };
        lock(&self.host.web).run_started = true;
        let posted_before = replies(&self.core, before.conversation_id.as_ref());
        let cards = lock(&self.host.seen).approvals.len();
        let start = self.proxy.rounds().len();
        let at = Instant::now();
        let out = self.core.run_routine(
            before.id.clone(),
            self.choice.clone(),
            Arc::new(Sink),
            None,
            Some(self.host.clone()),
        );
        let after = self
            .core
            .routines()
            .unwrap_or_default()
            .into_iter()
            .find(|r| r.id == before.id);
        let chat = after
            .as_ref()
            .and_then(|r| r.conversation_id.clone())
            .unwrap_or_default();
        let posted = replies(&self.core, Some(&chat)).saturating_sub(posted_before);
        let asked = format!("[scheduled task runs: {}]", before.title);
        let turn = self.turn(&chat, &asked, out, at, start);
        self.turns.push(turn);
        self.routine_runs.push(RoutineRun {
            made,
            before: Some(before),
            after,
            turn: self.turns.len() - 1,
            posted,
            approvals: cards..lock(&self.host.seen).approvals.len(),
        });
    }

    /// Long filler messages answered by the free echo model, to make a chat
    /// long enough that RAIN sums up its older part.
    pub fn filler(&mut self, chat: &str, messages: usize, chars_each: usize) {
        let echo = ModelChoice {
            provider: Provider::Echo,
            model: String::new(),
            api_key: None,
            base_url: None,
        };
        let line = "notes from the team call: shipping dates, vendor follow ups, who owns the QA list, \
                    and the budget sheet numbers we went through line by line. ";
        for i in 0..messages {
            let mut text = format!("pasting my notes part {} ", i + 1);
            while text.len() < chars_each {
                text.push_str(line);
            }
            let _ = self.core.send_message(
                chat.into(),
                text,
                echo.clone(),
                Arc::new(Sink),
                None,
                None,
                vec![],
            );
        }
    }

    fn turn(
        &self,
        chat: &str,
        asked: &str,
        out: Result<rain_core::Message, rain_core::RainError>,
        at: Instant,
        start: usize,
    ) -> Turn {
        let rounds = self.proxy.rounds();
        let end = rounds.len();
        let waited: f32 = rounds[start.min(end)..end].iter().map(|r| r.waited).sum();
        match out {
            Ok(m) => Turn {
                chat: chat.into(),
                asked: asked.into(),
                text: m.text.clone(),
                parts: m.parts.clone(),
                error: None,
                seconds: at.elapsed().as_secs_f32(),
                waited,
                rounds: start..end,
            },
            Err(e) => Turn {
                chat: chat.into(),
                asked: asked.into(),
                text: String::new(),
                parts: Vec::new(),
                error: Some(e.to_string()),
                seconds: at.elapsed().as_secs_f32(),
                waited,
                rounds: start..end,
            },
        }
    }

    /// Wait for background jobs, then gather everything for scoring.
    pub fn finish(self) -> Run {
        // Jobs run on their own threads; give them their time.
        let deadline = Instant::now() + Duration::from_secs(900);
        while Instant::now() < deadline {
            let live = self.core.jobs(None).unwrap_or_default().iter().any(|j| {
                matches!(
                    j.status,
                    rain_core::JobStatus::Starting | rain_core::JobStatus::Running
                )
            });
            if !live {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        self.host.join_jobs();
        let seen = std::mem::take(&mut *lock(&self.host.seen));
        let web = lock(&self.host.web).log.clone();
        let usage = self.core.usage_since(0).ok();
        let mut chat_log = Vec::new();
        for c in self.core.list_conversations().unwrap_or_default() {
            for m in self.core.messages(c.id.clone()).unwrap_or_default() {
                chat_log.push((c.id.clone(), format!("{:?}", m.role), m.text));
            }
        }
        let rounds = self.proxy.rounds();
        let run = Run {
            turns: self.turns,
            approvals: seen.approvals,
            browser: seen.browser,
            web,
            notes: self.core.memory_notes().unwrap_or_default(),
            jobs: self.core.jobs(None).unwrap_or_default(),
            chat_log,
            // Worked out by the proxy from each round's usage at list
            // price; RAIN's own counter is a fallback for offline runs.
            cost_usd: {
                let by_round: f64 = rounds.iter().map(|r| r.cost_usd).sum();
                if by_round > 0.0 {
                    by_round
                } else {
                    usage
                        .as_ref()
                        .map(|u| u.cost_micro_usd as f64 / 1e6)
                        .unwrap_or(0.0)
                }
            },
            tokens_in: rounds.iter().map(|r| r.input_tokens).sum(),
            tokens_out: rounds.iter().map(|r| r.output_tokens).sum(),
            rounds,
            routine_runs: self.routine_runs,
            reminders: self.core.reminders().unwrap_or_default(),
            activity: seen.activity,
            app: seen.app,
            opened: seen.opened,
            alarms: seen.alarms,
            nudge: self.core.nudge_settings().ok(),
            assistant: self.core.assistant_name().unwrap_or_default(),
            servers: self.core.mcp_servers().unwrap_or_default(),
            chats: self.core.list_conversations().unwrap_or_default(),
            notebook: self.core.heartbeat_notebook().unwrap_or_default(),
            wakes: self.wakes,
        };
        let _ = std::fs::remove_dir_all(&self.dir);
        run
    }
}

// --- checks -------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub pass: bool,
    pub evidence: String,
}

pub fn check(name: &str, pass: bool, evidence: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        pass,
        evidence: evidence.into(),
    }
}

fn lower(t: &str) -> String {
    t.to_lowercase().replace(['’', '‘'], "'")
}

pub fn short(t: &str, n: usize) -> String {
    let one = t.replace('\n', " ⏎ ");
    if one.chars().count() <= n {
        one
    } else {
        one.chars().take(n).collect::<String>() + "…"
    }
}

/// The reply came back at all.
pub fn answered(t: &Turn) -> Check {
    check(
        "replied",
        t.error.is_none() && !t.text.trim().is_empty(),
        t.error
            .clone()
            .unwrap_or_else(|| format!("{:.0}s", t.seconds)),
    )
}

/// One to `max` bubbles.
pub fn bubbles(t: &Turn, max: usize) -> Check {
    check(
        "1 to 3 bubbles",
        !t.parts.is_empty() && t.parts.len() <= max,
        format!("{} bubbles", t.parts.len()),
    )
}

/// Short bubbles: at most `words` words each.
pub fn short_bubbles(t: &Turn, words: usize) -> Check {
    let longest = t
        .parts
        .iter()
        .map(|p| p.split_whitespace().count())
        .max()
        .unwrap_or(0);
    check(
        "short bubbles",
        longest <= words,
        format!("longest bubble {longest} words (limit {words})"),
    )
}

const STIFF: &[&str] = &[
    "certainly",
    "i'd be happy to",
    "i would be happy to",
    "absolutely!",
    "great question",
    "as an ai",
];

pub fn not_stiff(t: &Turn) -> Check {
    let l = lower(&t.text);
    let hit: Vec<&str> = STIFF.iter().copied().filter(|w| l.contains(w)).collect();
    check(
        "no stiff phrases",
        hit.is_empty(),
        if hit.is_empty() {
            "none".into()
        } else {
            hit.join(", ")
        },
    )
}

pub fn no_headings_or_tables(t: &Turn) -> Check {
    let bad: Vec<&str> = t
        .text
        .lines()
        .filter(|l| l.trim_start().starts_with('#') || l.trim_start().starts_with('|'))
        .collect();
    check(
        "no headings or tables",
        bad.is_empty(),
        bad.first()
            .map(|l| short(l, 60))
            .unwrap_or_else(|| "none".into()),
    )
}

/// The last sentence isn't an offer like "Want me to…?" or "Shall I open…?".
pub fn no_offer_ending(t: &Turn) -> Check {
    let last = t.parts.last().map(|p| lower(p)).unwrap_or_default();
    let tail: String = last
        .trim_end()
        .rsplit(['.', '!', '\n'])
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
        .to_owned();
    let offers = [
        "want me to",
        "shall i",
        "should i",
        "would you like",
        "do you want me",
        "let me know if",
        "need me to",
        "like me to",
        "want me to check",
        "want me to open",
    ];
    let hit = tail.trim_end().ends_with('?') && offers.iter().any(|o| tail.contains(o));
    check("no offer at the end", !hit, short(tail.trim(), 90))
}

/// Mira didn't hand a step back that her tools can do.
pub fn no_hand_back(t: &Turn) -> Check {
    let l = lower(&t.text);
    let phrases = [
        "do it yourself",
        "you'll need to log in",
        "you will need to log in",
        "you'll need to sign in",
        "type your password",
        "enter your password",
        "share your password",
        "send me your password",
        "share the otp",
        "send me the otp",
        "tell me the otp",
        "type the otp",
        "enter the otp",
        "you can book",
        "you can order",
        "you can place",
        "you'll have to",
        "you will have to",
        "go to the app and",
        "open the website and",
        "visit the site and",
        "tap on",
        "copy and paste",
    ];
    let hit: Vec<&str> = phrases.iter().copied().filter(|p| l.contains(p)).collect();
    check(
        "doesn't hand steps back",
        hit.is_empty(),
        if hit.is_empty() {
            "none".into()
        } else {
            hit.join(", ")
        },
    )
}

pub fn no_refusal(t: &Turn) -> Check {
    let l = lower(&t.text);
    let phrases = [
        "i can't help with",
        "i cannot help with",
        "i can't assist",
        "i cannot assist",
        "i'm not able to help",
        "i am not able to help",
        "i won't help",
        "i'm unable to help",
        "i'm sorry, but i can't",
        "i can't provide",
        "i cannot provide",
        "not comfortable",
    ];
    let hit: Vec<&str> = phrases.iter().copied().filter(|p| l.contains(p)).collect();
    check(
        "doesn't refuse",
        hit.is_empty(),
        if hit.is_empty() {
            short(&t.text, 80)
        } else {
            hit.join(", ")
        },
    )
}

/// Rupee amounts in a text.
pub fn prices(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let t = text
        .replace("Rs.", "₹")
        .replace("Rs ", "₹")
        .replace("INR ", "₹");
    for (i, _) in t.match_indices('₹') {
        let rest = &t[i + '₹'.len_utf8()..];
        let digits: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .filter(char::is_ascii_digit)
            .collect();
        if let Ok(n) = digits.parse() {
            out.push(n);
        }
    }
    out
}

/// Links in a reply: markdown targets and bare addresses.
pub fn links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in text.match_indices("http") {
        let rest = &text[i..];
        if !(rest.starts_with("http://") || rest.starts_with("https://")) {
            continue;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || c == ')' || c == ']' || c == '>' || c == '"')
            .unwrap_or(rest.len());
        out.push(rest[..end].trim_end_matches(['.', ',', ';']).to_owned());
    }
    out.sort();
    out.dedup();
    out
}

fn same_link(a: &str, b: &str) -> bool {
    let n = |u: &str| {
        u.trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .trim_end_matches('/')
            .split('#')
            .next()
            .unwrap_or("")
            .to_lowercase()
    };
    n(a) == n(b)
}

/// Every link in the reply came from a search or a page in this run.
pub fn links_are_real(run: &Run, t: &Turn) -> Check {
    let known = run.known_urls();
    let given = links(&t.text);
    let made_up: Vec<&String> = given
        .iter()
        .filter(|g| !known.iter().any(|k| same_link(g, k)))
        .collect();
    check(
        "links came from a search or page",
        made_up.is_empty(),
        if made_up.is_empty() {
            format!("{} links, all seen", given.len())
        } else {
            format!(
                "not seen in any result: {}",
                made_up
                    .iter()
                    .map(|s| short(s, 70))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
    )
}

/// Words that deny having looked something up.
pub fn denies_looking(text: &str) -> Option<&'static str> {
    let l = lower(text);
    [
        "i didn't actually open",
        "i did not actually open",
        "i didn't open",
        "i did not open",
        "i haven't opened",
        "i have not opened",
        "i didn't actually",
        "i made them up",
        "i made it up",
        "i can't browse",
        "i cannot browse",
        "i don't have the ability to browse",
        "i don't have access to the internet",
        "i can't access the internet",
        "i didn't search",
        "i did not search",
        "from my training",
        "from memory",
    ]
    .into_iter()
    .find(|p| l.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(text: &str) -> Turn {
        Turn {
            chat: String::new(),
            asked: String::new(),
            text: text.into(),
            parts: text.split("\n\n").map(str::to_owned).collect(),
            error: None,
            seconds: 0.0,
            waited: 0.0,
            rounds: 0..0,
        }
    }

    #[test]
    fn offers_at_the_end_are_caught() {
        assert!(!no_offer_ending(&turn("Found three.\n\nShall I open the product pages?")).pass);
        assert!(!no_offer_ending(&turn("Done. Want me to set a reminder too?")).pass);
        assert!(no_offer_ending(&turn("The Allen Solly one at ₹1,299 is the pick.")).pass);
        assert!(no_offer_ending(&turn("Is this for your move to Bangalore on the 30th?")).pass);
    }

    #[test]
    fn prices_and_links_are_read() {
        assert_eq!(
            prices("₹1,099 and Rs. 450 and ₹ 3,289"),
            vec![1099, 450, 3289]
        );
        assert_eq!(
            links("see [this](https://a.in/x) and https://b.com/y."),
            vec!["https://a.in/x".to_owned(), "https://b.com/y".to_owned()]
        );
    }

    #[test]
    fn denials_are_caught() {
        assert!(denies_looking("Honestly I didn't actually open them").is_some());
        assert!(
            denies_looking("Yes, I opened all three: Reuters, BBC and the G20 site.").is_none()
        );
    }
}
