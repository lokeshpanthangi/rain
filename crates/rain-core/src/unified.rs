//! The tools the model sees: a few broad ones with an `action`, in place of
//! the forty narrow ones the core runs. Fewer tools means a smaller prompt
//! and fewer wrong picks; the code does the fiddly part (times in plain
//! words, defaults, old names) so the model's work stays small.
//!
//! The narrow tools stay inside: a call to `schedule` becomes one or more
//! calls to them. A tool the model names by its old name still runs. What a
//! call leaves out gets a safe default, a field that doesn't fit is ignored,
//! and a missing one comes back as one short line for the model to fix.
//! Steps that pay, send or wipe memory are never guessed: they keep the
//! person's card.

use std::collections::HashMap;

use rain_llm::{Tool, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

use crate::assist::{self, Clock};
use crate::when::{self, Until};
use crate::{RainCore, RainError, ToolApproval, ToolHost, Toolkit, mcp, memory};

pub(crate) const SCHEDULE: &str = "schedule";
pub(crate) const MEMORY: &str = "memory";
pub(crate) const DOCUMENT: &str = "document";
pub(crate) const PLACES: &str = "places";
pub(crate) const MESSAGES: &str = "messages";
pub(crate) const BROWSER: &str = "browser";

/// The narrow tools the broad ones stand for; the model isn't offered them.
const INSIDE: &[&str] = &[
    "remember",
    "update_memory",
    "forget",
    "search_memory",
    "read_on",
    "add_task",
    "list_tasks",
    "complete_task",
    "set_reminder",
    "set_alarm",
    "list_reminders",
    "cancel_reminder",
    "add_routine",
    "list_routines",
    "change_routine",
    "delete_routine",
    "search_mail",
    "read_mail",
    "list_events",
    "find_places",
    "plan_route",
    "save_place",
    "spend_summary",
    "search_texts",
    "upcoming_bills",
    "upcoming_trips",
    "save_bill",
    "mark_bill_paid",
    "save_trip",
    "make_document",
    "edit_pdf",
    "make_image",
    "browser_open",
    "browser_read",
    "browser_tap",
    "browser_type",
    "browser_scroll",
    "browser_back",
    "browser_show",
    "browser_close",
];

/// After this many failed tries at one step, the model is told to stop and
/// say plainly what it couldn't do.
pub(crate) const MAX_BAD_TRIES: u32 = 2;

/// Added to a result after the second failed try at the same step.
pub(crate) const GIVE_UP: &str = "\n\n[From RAIN: this step failed twice. Don't try it again the same \
way. Try another way if there is one; otherwise tell the person plainly, in a line, what you \
couldn't do.]";

/// What makes one try the same step as another: its action and type.
pub(crate) fn step_of(input: &Value) -> String {
    ["action", "type", "change", "url", "ref"]
        .iter()
        .filter_map(|k| input[*k].as_str())
        .collect::<Vec<_>>()
        .join("/")
}

/// A clock time alone, like "21:00", "9 PM" or "9:30am", in minutes after
/// midnight. None for anything with a day in it.
fn bare_clock(words: &str) -> Option<u32> {
    let w = words.trim().to_ascii_lowercase().replace(' ', "");
    let (num, half) = if let Some(n) = w.strip_suffix("am") {
        (n, Some(false))
    } else if let Some(n) = w.strip_suffix("pm") {
        (n, Some(true))
    } else {
        (w.as_str(), None)
    };
    let (h, m) = match num.split_once([':', '.']) {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => (num.parse::<u32>().ok()?, 0),
    };
    if m >= 60 || h > 23 || (half.is_some() && !(1..=12).contains(&h)) {
        return None;
    }
    let h = match half {
        Some(true) if h < 12 => h + 12,
        Some(false) if h == 12 => 0,
        _ => h,
    };
    Some(h * 60 + m)
}

/// The set times of a repeat inside a window on each day, like every 2
/// hours from 09:00 until 21:00: ["09:00", "11:00", …, "21:00"].
fn daily_window(
    every: Option<u32>,
    from: Option<String>,
    until: Option<&str>,
) -> Option<Vec<String>> {
    let every = every.filter(|e| (30..1440).contains(e))?;
    let (from, until) = (bare_clock(from.as_deref()?)?, bare_clock(until?)?);
    if until <= from {
        return None;
    }
    let n = (until - from) / every + 1;
    (2..=24).contains(&n).then(|| {
        (0..n)
            .map(|k| {
                let m = from + k * every;
                format!("{:02}:{:02}", m / 60, m % 60)
            })
            .collect()
    })
}

thread_local! {
    /// A broad call already said what it does: its inner steps stay quiet,
    /// so a reminder being set never shows as "Looking at your trips".
    static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// True while a broad call's own line is on screen.
pub(crate) fn said_already() -> bool {
    SAID.with(std::cell::Cell::get)
}

fn clip(t: &str, n: usize) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n {
        t
    } else {
        format!("{}…", t.chars().take(n - 1).collect::<String>())
    }
}

/// What a broad call does, in the person's words, for the line in the chat.
fn an(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

pub(crate) fn describe(name: &str, input: &Value) -> Option<String> {
    let s = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let act = s("action").unwrap_or("");
    let what = s("text").or_else(|| s("prompt")).map(|t| clip(t, 40));
    let when = s("when").map(|t| clip(t, 24));
    let thing = |k: &str| match s("type").unwrap_or(k) {
        "routine" => "scheduled task",
        "task" => "to-do",
        "bill" => "bill",
        "trip" => "trip",
        "event" => "event",
        _ => "reminder",
    };
    Some(match name {
        SCHEDULE => match act {
            "add" | "" => {
                let kind =
                    if s("repeat").is_some() || s("type") == Some("routine") || s("kind").is_some()
                    {
                        "scheduled task"
                    } else {
                        thing("reminder")
                    };
                let kind = if input.get("ring").and_then(Value::as_bool) == Some(true) {
                    "alarm"
                } else {
                    kind
                };
                match (what, when) {
                    (Some(w), Some(t)) => format!("Setting {} {kind}: {w}, {t}", an(kind)),
                    (Some(w), None) => format!("Setting {} {kind}: {w}", an(kind)),
                    _ => format!("Setting {} {kind}", an(kind)),
                }
            }
            "list" => match s("type") {
                Some("trip") => "Looking at your trips".into(),
                Some("bill") => "Looking at your bills".into(),
                Some("event") => "Looking at your calendar".into(),
                Some("task") => "Looking at your to-dos".into(),
                Some("routine") => "Looking at your scheduled tasks".into(),
                Some("reminder") => "Looking at your reminders".into(),
                _ => "Looking at what's coming up".into(),
            },
            "change" => format!("Changing {} {}", an(thing("reminder")), thing("reminder")),
            "pause" => "Pausing a scheduled task".into(),
            "resume" => "Starting a scheduled task again".into(),
            "delete" => format!("Deleting {} {}", an(thing("reminder")), thing("reminder")),
            "done" => format!(
                "Marking {} {} done",
                an(thing("reminder")),
                thing("reminder")
            ),
            _ => return None,
        },
        MEMORY => match act {
            "search" => "Looking through what I know about you".into(),
            "forget" => "Forgetting a note".into(),
            "update" => "Updating a note".into(),
            _ => "Saving to memory".into(),
        },
        DOCUMENT => match act {
            "edit" => "Editing the file".into(),
            "image" => "Making an image".into(),
            _ => match s("kind") {
                Some(k) => format!("Making a {} file", k.to_uppercase()),
                None => "Making a file".into(),
            },
        },
        PLACES => match act {
            "route" => "Working out the route".into(),
            "save" => "Saving a place".into(),
            _ => match s("query").or_else(|| s("what")) {
                Some(q) => format!("Finding places: {}", clip(q, 40)),
                None => "Finding places".into(),
            },
        },
        MESSAGES => match (act, s("source")) {
            ("spend", _) => "Adding up your spending".into(),
            (_, Some("sms" | "texts")) => "Reading your texts".into(),
            (_, Some(src)) if src.contains("mail") => "Reading your mail".into(),
            _ => "Reading your messages".into(),
        },
        crate::connect::CONNECTIONS => match (act, s("name")) {
            ("add" | "connect", Some(n)) => format!("Connecting {}", clip(n, 30)),
            ("sign_in", Some(n)) => format!("Opening the {} sign-in", clip(n, 30)),
            ("remove", Some(n)) => format!("Removing {}", clip(n, 30)),
            _ => "Looking at your connections".into(),
        },
        crate::notebook::NOTEBOOK => match act {
            "read" | "show" | "list" | "" => "Reading my notebook".into(),
            "done" | "tick" | "complete" => "Ticking off a to-do".into(),
            "remove" | "delete" => "Tidying my notebook".into(),
            _ => "Writing in my notebook".into(),
        },
        crate::settings::SETTINGS => match (act, s("key")) {
            ("show" | "list" | "", None) => "Reading RAIN's settings".into(),
            (_, Some(k)) => format!("Changing {}", k.replace('_', " ")),
            _ => "Changing a setting".into(),
        },
        _ => return None,
    })
}

/// How many items a list gives when nothing narrows it.
const LIST_MAX: usize = 20;
/// The days a list covers when no dates are given.
const LIST_DAYS: i64 = 7;

/// The tools offered to the model, made from the ones the core has. The
/// same core gives the same list, in the same order, every time, so the
/// provider's prompt cache keeps hitting.
pub(crate) fn offer(tools: &[Tool]) -> Vec<Tool> {
    let has = |name: &str| tools.iter().any(|t| t.name == name);
    let mut out = Vec::new();
    if has("browser_open") {
        out.push(browser_tool());
    }
    if has("set_reminder") || has("add_task") {
        out.push(schedule_tool(has("list_events"), has("save_bill")));
    }
    if has("remember") {
        out.push(memory_tool());
    }
    if has("make_document") {
        out.push(document_tool());
    }
    if has("find_places") {
        out.push(places_tool());
    }
    if has("search_mail") || has("search_texts") {
        out.push(messages_tool(has("search_mail"), has("search_texts")));
    }
    out.push(crate::settings::tool());
    out.push(crate::connect::tool());
    out.push(crate::notebook::tool());
    out.extend(
        tools
            .iter()
            .filter(|t| !INSIDE.contains(&t.name.as_str()))
            .cloned(),
    );
    out
}

fn browser_tool() -> Tool {
    // The tap's words about the order card are the rule that keeps a
    // payment behind the person's own tap: keep them whole.
    assist::tool(
        BROWSER,
        "The phone's browser (runs scripts, keeps its sign-ins), for pages that must be used: \
         forms, script sites, their accounts. To only read a page, fetch_page is faster. Each \
         action returns the page as text with numbered controls like `[e4 button] Add to cart`; \
         an `item` is a tappable row.\n\
         - open `url`, read, scroll `direction`, back, show (on their screen), close.\n\
         - tap: `ref`, or the words on it as `text` when it isn't listed. They're asked before a \
         tap that could book, buy, pay, send, post, sign up, delete or accept terms. A pay or \
         place-order button needs `order` (item, seller, total from the page): RAIN shows them \
         one card, and only their tap on Pay places it. On a page that shows the total and how \
         they pay, any button needs `order`, Buy Now too. Never tap through what they didn't ask \
         for.\n\
         - type: into the box `ref` (`submit` presses Enter). Never passwords or codes: use \
         browser_secret.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["open", "read", "tap", "type", "scroll", "back", "show", "close"] },
                "url": { "type": "string" },
                "ref": { "type": "string", "description": "A control's ref from the last read, like e4" },
                "text": { "type": "string", "description": "tap: the words on it; type: what to type" },
                "submit": { "type": "boolean" },
                "direction": { "type": "string", "enum": ["down", "up"] },
                "order": {
                    "type": "object",
                    "description": "tap on a pay or place-order button: the order as the page shows it",
                    "properties": {
                        "item": { "type": "string" },
                        "seller": { "type": "string" },
                        "total": { "type": "string" }
                    }
                }
            },
            "required": ["action"]
        }),
    )
}

fn schedule_tool(events: bool, bills: bool) -> Tool {
    let mut types = vec!["reminder", "routine", "task"];
    if bills {
        types.extend(["bill", "trip"]);
    }
    if events {
        types.push("event");
    }
    assist::tool(
        SCHEDULE,
        &format!(
            "Everything with a time: reminders, routines, tasks{}{}.\n\
             - A repeat is a routine. `kind` notify just sends its line (`text`, or the exact \
             words in `prompt`), as often as every 5 minutes, and can run until they say they're \
             done; a plain nudge is notify. `kind` agent has you work each run (check, search, \
             draft), `prompt` being the work, 15 minutes apart at most often.\n\
             - `when` in plain words (\"tmrw 6\", \"in 20 min\", \"friday 7pm\"). 12 AM is \
             midnight; said in the evening, tonight's. No time means 9 AM tomorrow. `repeat` like \
             \"every 5 minutes\" or \"daily\".\n\
             - A routine may have a `start`, an end in `until` (\"31 Dec\", \"2 AM\", \"done\") \
             or a `count`, and stops by itself. An end only you can judge (\"until he replies\") \
             goes in `stop_when`: each run tells you, and you pause it once it's met.\n\
             - Something for you to DO at a time (\"order at 2\", \"check the fare at 6\") is \
             a routine of `kind` agent with `count` 1, `when` and `prompt` (the work, to \
             yourself). You run then and do it up to their tap: an order stops at Pay, and any \
             OTP is theirs to type; RAIN's notification tells them. A reminder or alarm only \
             rings, and you can't call them.\n\
             - `ring`: an alarm in the Clock app (within 24 hours).\n\
             - list: by `type` and `from`/`to`; nothing given is the next 7 days.\n\
             - done: they did it; ends a repeat and every ring still to come.\n\
             Set it up and say the day and time back in one line.",
            if bills { ", bills, trips" } else { "" },
            if events {
                ", calendar events (read only)"
            } else {
                ""
            },
        ),
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "list", "change", "pause", "resume", "delete", "done"] },
                "type": { "type": "string", "enum": types },
                "id": { "type": "string", "description": "the id from a list" },
                "text": { "type": "string", "description": "short, like \"Wish Ravi\"" },
                "when": { "type": "string" },
                "repeat": { "type": "string" },
                "until": { "type": "string" },
                "start": { "type": "string", "description": "routine: first day" },
                "count": { "type": "integer", "description": "routine: runs, then it stops" },
                "stop_when": { "type": "string", "description": "routine: when to stop, in words" },
                "ring": { "type": "boolean" },
                "prompt": { "type": "string", "description": "routine: the work each run, to yourself" },
                "days": { "type": "array", "items": { "type": "string" }, "description": "routine: like [\"mon\",\"fri\"]" },
                "times": { "type": "array", "items": { "type": "string" }, "description": "routine: like [\"08:00\",\"18:30\"]" },
                "from": { "type": "string", "description": "list: first day; trip: origin" },
                "to": { "type": "string", "description": "list: last day; trip: destination" },
                "amount": { "type": "number", "description": "bill: rupees" },
                "kind": { "type": "string", "description": "routine: notify or agent; bill: subscription, bill, card, loan, insurance, recharge" },
                "place": { "type": "string", "description": "task: kind of place, like pharmacy" },
                "mode": { "type": "string", "enum": ["train", "flight"] },
                "number": { "type": "string", "description": "trip: train or flight number" },
                "pnr": { "type": "string" },
                "seats": { "type": "string" }
            },
            "required": ["action"]
        }),
    )
}

fn memory_tool() -> Tool {
    assist::tool(
        MEMORY,
        "Notes about the person that last: facts, people, places, likes, habits, plans with their \
         day. RAIN adds the date. The [m…] tags in the context note are each note's `ref`.\n\
         - add: `text`, and for a plan or event its `day`.\n\
         - update: `ref` and the `text` as it should read now.\n\
         - search: `text` to look for.\n\
         - forget: `ref`. `ref` \"all\" wipes everything, only when they ask, and they confirm on \
         a card.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "update", "search", "forget"] },
                "text": { "type": "string" },
                "ref": { "type": "string" },
                "day": { "type": "string", "description": "YYYY-MM-DD or plain words" },
                "kind": { "type": "string", "enum": ["about", "person", "place", "plan", "like", "habit", "note"] }
            },
            "required": ["action"]
        }),
    )
}

fn document_tool() -> Tool {
    assist::tool(
        DOCUMENT,
        "Files that come with your reply.\n\
         - make: `kind`, `title`, and `content` in Markdown (pdf, docx, md, txt), `slides` (pptx: \
         each {layout: title or points, title, points}) or `sheets` (xlsx, csv: each {name, \
         rows}, header first).\n\
         - edit: a PDF in the chat by `file`, `change` keep_pages, delete_pages, rotate, merge, \
         add_text, page_numbers, read_form, fill_form or read_text, with `pages`, `degrees`, \
         `others`, `text`, `fields` as needed.\n\
         - image: an `svg` saved as a PNG named `title`.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["make", "edit", "image"] },
                "kind": { "type": "string", "enum": ["pdf", "docx", "pptx", "xlsx", "csv", "md", "txt"] },
                "title": { "type": "string" },
                "content": { "type": "string" },
                "slides": { "type": "array", "items": { "type": "object" } },
                "sheets": { "type": "array", "items": { "type": "object" } },
                "dark": { "type": "boolean" },
                "file": { "type": "string" },
                "change": { "type": "string" },
                "pages": { "type": "string" },
                "degrees": { "type": "integer" },
                "others": { "type": "array", "items": { "type": "string" } },
                "text": { "type": "string" },
                "fields": { "type": "object" },
                "position": { "type": "string" },
                "svg": { "type": "string" },
                "width": { "type": "integer" }
            },
            "required": ["action"]
        }),
    )
}

fn places_tool() -> Tool {
    assist::tool(
        PLACES,
        "The map, from where the person is.\n\
         - find: `what`, a kind of place or a name, near them (`limit` up to 10).\n\
         - route: `stops` in order (each {place} or {task_id}), `mode` car, bike or foot, `end` \
         home, start or none. The map opens on their screen.\n\
         - save: a place's `name` (like home or work) and `address`.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["find", "route", "save"] },
                "what": { "type": "string" },
                "limit": { "type": "integer" },
                "stops": { "type": "array", "items": { "type": "object" } },
                "mode": { "type": "string", "enum": ["car", "bike", "foot"] },
                "end": { "type": "string", "enum": ["home", "start", "none"] },
                "name": { "type": "string" },
                "address": { "type": "string" }
            },
            "required": ["action"]
        }),
    )
}

fn messages_tool(mail: bool, sms: bool) -> Tool {
    let sources: Vec<&str> = [("mail", mail), ("sms", sms)]
        .iter()
        .filter(|(_, on)| *on)
        .map(|(s, _)| *s)
        .collect();
    let mut lines = vec![
        "The person's own messages, read on this phone.".to_owned(),
        "- search: `query` (a name, a word) over the last `days` (7 if left out).".to_owned(),
    ];
    if mail {
        lines.push("- read: one mail by its `id` from a search.".into());
    }
    if sms {
        lines.push(
            "- spend: what their bank texts say they spent, for `period` today, week, month or \
             last_month."
                .into(),
        );
    }
    assist::tool(
        MESSAGES,
        &lines.join("\n"),
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["search", "read", "spend"] },
                "source": { "type": "string", "enum": sources },
                "query": { "type": "string" },
                "days": { "type": "integer" },
                "id": { "type": "string" },
                "group": { "type": "string", "description": "sms: spending, money in, bills and dues, deliveries, offers, people or other" },
                "period": { "type": "string", "enum": ["today", "week", "month", "last_month"] }
            },
            "required": ["action"]
        }),
    )
}

/// A word of the model's, made plain: lower case, spaces as underscores.
fn word(input: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        input[*k]
            .as_str()
            .map(|s| s.trim().to_lowercase().replace([' ', '-'], "_"))
            .filter(|s| !s.is_empty())
    })
}

/// The first of `keys` that holds words.
fn text(input: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| match &input[*k] {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

/// A copy of `input` without `drop`, for the narrow tool.
fn without(input: &Value, drop: &[&str]) -> Value {
    let mut map = input.as_object().cloned().unwrap_or_default();
    for k in drop {
        map.remove(*k);
    }
    Value::Object(map)
}

fn call(id: &str, name: &str, input: Value) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        input,
    }
}

/// What the person asked for, in kinds of schedule item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Reminder,
    Routine,
    Task,
    Bill,
    Trip,
    Event,
}

fn kind_of(word: &str) -> Option<Kind> {
    let w = word.trim_end_matches('s');
    Some(match w {
        "reminder" | "remind" | "alarm" | "alert" | "notification" | "ring" | "wake_up" => {
            Kind::Reminder
        }
        "routine" | "repeat" | "recurring" | "habit" | "nag" | "repeating" => Kind::Routine,
        "task" | "todo" | "to_do" | "errand" | "chore" => Kind::Task,
        "bill" | "payment" | "due" | "subscription" | "renewal" | "emi" => Kind::Bill,
        "trip" | "flight" | "train" | "travel" | "journey" => Kind::Trip,
        "event" | "calendar" | "meeting" | "appointment" => Kind::Event,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Add,
    List,
    Change,
    Delete,
    Done,
}

fn act_of(word: &str) -> Option<Act> {
    Some(match word {
        "add" | "set" | "create" | "new" | "make" | "schedule" | "save" | "remind" | "start" => {
            Act::Add
        }
        "list" | "show" | "get" | "view" | "upcoming" | "find" | "search" | "check" | "read" => {
            Act::List
        }
        "change" | "update" | "edit" | "move" | "reschedule" | "modify" | "pause" | "resume" => {
            Act::Change
        }
        "delete" | "remove" | "cancel" | "clear" | "stop" | "unset" => Act::Delete,
        "done" | "complete" | "completed" | "finish" | "finished" | "paid" | "mark_done"
        | "mark_paid" | "did_it" | "end" => Act::Done,
        _ => return None,
    })
}

/// Keeps inner lines quiet for as long as it lives.
struct Hush(bool);

impl Hush {
    fn new(on: bool) -> Self {
        let was = SAID.with(|c| c.replace(on || c.get()));
        Hush(was)
    }
}

impl Drop for Hush {
    fn drop(&mut self) {
        SAID.with(|c| c.set(self.0));
    }
}

fn fix(id: &str, line: &str) -> ToolResult {
    ToolResult {
        call_id: id.to_owned(),
        content: line.to_owned(),
        is_error: true,
    }
}

fn ok(id: &str, content: String) -> ToolResult {
    ToolResult {
        call_id: id.to_owned(),
        content,
        is_error: false,
    }
}

impl RainCore {
    /// Run a call the model made, by a broad tool's name, a narrow one's or
    /// a connection's. Gives back the result and the narrow calls it ran,
    /// for the reply's record and the counts.
    pub(crate) fn run_offered(
        &self,
        given: &ToolCall,
        kit: &mut Toolkit,
        host: Option<&dyn ToolHost>,
        clients: &mut HashMap<String, mcp::Client>,
    ) -> (ToolResult, Vec<ToolCall>) {
        let id = given.id.as_str();
        let input = if given.input.is_object() {
            given.input.clone()
        } else {
            json!({})
        };
        // A result cut short goes on with `more`, whatever tool gave it.
        if let Some(more) = text(&input, &["more"]) {
            let c = call(id, "read_on", json!({ "id": more }));
            let out = self.run_tool(&c, kit, host, clients);
            return (out, vec![c]);
        }
        // Say what this call does, in its own words, and keep its inner
        // steps from saying something else.
        let said = describe(&given.name, &input);
        if let (Some(line), Some(h)) = (&said, host) {
            h.on_activity(line.clone());
        }
        let _quiet = Hush::new(said.is_some());
        let mapped: Result<Vec<ToolCall>, String> = match given.name.as_str() {
            BROWSER => browser_call(id, &input).map(|c| vec![c]),
            MEMORY => match self.memory_call(id, &input, host) {
                Ok(Some(c)) => Ok(vec![c]),
                Ok(None) => return (ok(id, "Everything in memory is forgotten.".into()), vec![]),
                Err(line) => Err(line),
            },
            DOCUMENT => document_call(id, &input).map(|c| vec![c]),
            PLACES => places_call(id, &input).map(|c| vec![c]),
            MESSAGES => messages_calls(id, &input, kit),
            SCHEDULE => return self.schedule(id, &input, kit, host, clients),
            crate::settings::SETTINGS => {
                return (self.settings_call(id, &input, kit, host), vec![]);
            }
            crate::connect::CONNECTIONS => {
                return (self.connections_call(id, &input, kit, host), vec![]);
            }
            crate::notebook::NOTEBOOK => {
                return (self.notebook_call(id, &input), vec![]);
            }
            _ => Ok(vec![given.clone()]),
        };
        let calls = match mapped {
            Ok(calls) => calls,
            Err(line) => return (fix(id, &line), vec![]),
        };
        let mut outs = Vec::with_capacity(calls.len());
        for c in &calls {
            outs.push(self.run_tool(c, kit, host, clients));
        }
        (join(id, outs), calls)
    }

    fn memory_call(
        &self,
        id: &str,
        input: &Value,
        host: Option<&dyn ToolHost>,
    ) -> Result<Option<ToolCall>, String> {
        let words = text(input, &["text", "content", "note", "query", "what"]);
        let tag = text(input, &["ref", "id", "tag"]);
        let act = word(input, &["action", "do"]).unwrap_or_else(|| {
            match (&tag, &words) {
                (Some(_), Some(_)) => "update",
                (Some(_), None) => "forget",
                _ => "add",
            }
            .into()
        });
        let day = text(input, &["day", "date", "when"]).map(|d| {
            let clock = self.clock();
            if clock.is_day(&d) {
                d
            } else {
                when::parse(&d, &clock, self.now()).map_or(d, |t| clock.day(t))
            }
        });
        // A note with a date in its words ("Mom's birthday is 9 March") keeps
        // that day even when the model gave none, so it can come up then.
        let day = day.or_else(|| {
            let clock = self.clock();
            words
                .as_deref()
                .and_then(|w| day_in_words(w, &clock.day(self.now())))
        });
        let mut base = Map::new();
        if let Some(day) = day {
            base.insert("day".into(), json!(day));
        }
        if let Some(kind) = text(input, &["kind", "type"]) {
            base.insert("kind".into(), json!(kind));
        }
        match act.as_str() {
            "add" | "save" | "remember" | "new" | "note" => {
                let words = words.ok_or("memory add needs `text`: the note.")?;
                base.insert("text".into(), json!(words));
                Ok(Some(call(id, "remember", Value::Object(base))))
            }
            "update" | "change" | "edit" | "correct" => {
                let tag = tag.ok_or("memory update needs `ref`, the note's [m…] tag.")?;
                let words =
                    words.ok_or("memory update needs `text`: the note as it should read now.")?;
                base.insert("ref".into(), json!(tag));
                base.insert("text".into(), json!(words));
                Ok(Some(call(id, "update_memory", Value::Object(base))))
            }
            "search" | "find" | "look" | "list" | "recall" | "get" => {
                let words = words
                    .or(tag)
                    .ok_or("memory search needs `text` to look for.")?;
                Ok(Some(call(id, "search_memory", json!({ "query": words }))))
            }
            "forget" | "delete" | "remove" | "clear" | "wipe" => {
                let all = [&tag, &words].iter().any(|v| {
                    v.as_deref().is_some_and(|w| {
                        w.eq_ignore_ascii_case("all") || w.eq_ignore_ascii_case("everything")
                    })
                });
                if all {
                    self.forget_everything(host)?;
                    return Ok(None);
                }
                let tag = tag.ok_or(
                    "memory forget needs `ref`, the note's [m…] tag. Search first to find it.",
                )?;
                Ok(Some(call(id, "forget", json!({ "ref": tag }))))
            }
            other => Err(format!(
                "memory has no action \"{other}\": use add, update, search or forget."
            )),
        }
    }

    /// Every note gone, only after the person's yes on a card.
    fn forget_everything(&self, host: Option<&dyn ToolHost>) -> Result<(), String> {
        let host = host.ok_or("Memory can only be wiped while the person is here.")?;
        let notes = self.memory_notes().map_err(|e| e.to_string())?;
        if notes.is_empty() {
            return Ok(());
        }
        let allowed = host.approve(ToolApproval {
            connection: self.card_name(),
            action: "Forget everything in memory".into(),
            details: format!(
                "All {} notes about you will be deleted. You can't undo this here.",
                notes.len()
            ),
        });
        if !allowed {
            return Err("The person said no, so memory stays as it is.".into());
        }
        let db = self.db();
        for note in notes {
            memory::forget(&db, &note.id, memory::BY_CHAT).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The schedule tool: reminders, routines, tasks, bills, trips, events.
    fn schedule(
        &self,
        id: &str,
        input: &Value,
        kit: &mut Toolkit,
        host: Option<&dyn ToolHost>,
        clients: &mut HashMap<String, mcp::Client>,
    ) -> (ToolResult, Vec<ToolCall>) {
        let clock = self.clock();
        let at = self.now();
        let item_id = text(input, &["id", "ref"]);
        let words = text(input, &["text", "title", "what", "label", "name", "about"]);
        let when_words = text(
            input,
            &["when", "at", "time", "due", "day", "date", "start"],
        );
        let repeat_words = text(
            input,
            &["repeat", "every", "every_minutes", "interval", "frequency"],
        );
        let prompt = text(input, &["prompt", "instruction", "work"]);
        // The person's own repeat wins over a call that left it out, and an
        // end they never gave isn't made up.
        let person_repeat = person_repeat(&kit.asked, words.as_deref().or(prompt.as_deref()));
        let no_end = person_repeat.is_some() && !when::names_end(&kit.asked);
        let until_words = text(input, &["until", "till", "end"]).filter(|_| !no_end);
        let dropped_end = no_end && text(input, &["until", "till", "end"]).is_some();
        let list_of = |key: &str| -> Vec<String> {
            match &input[key] {
                Value::Array(a) => a
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect(),
                Value::String(s) if !s.trim().is_empty() => {
                    s.split(',').map(|p| p.trim().to_owned()).collect()
                }
                _ => vec![],
            }
        };
        let days = list_of("days");
        // "Every 2 hours from 9 AM until 9 PM" is a window on each day, not
        // a span that ends tonight: it becomes set times, every day.
        let window = daily_window(
            repeat_words.as_deref().and_then(when::every),
            text(input, &["from", "from_time"]).or_else(|| when_words.clone()),
            until_words.as_deref(),
        );
        let times = window.clone().unwrap_or_else(|| list_of("times"));
        // A routine's start, end, run count and the words that end it.
        let start_at = text(input, &["start", "starting", "begin", "from_day"])
            .and_then(|w| day_start(&w, &clock, at).or_else(|| when::parse(&w, &clock, at)))
            .or_else(|| {
                when_words
                    .as_deref()
                    .and_then(|w| when::parse(w, &clock, at))
                    .filter(|t| *t > at + 86_400)
                    .and_then(|t| clock.day_start(&clock.day(t)))
            });
        let runs = input
            .get("count")
            .or_else(|| input.get("runs"))
            .and_then(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .or_else(|| v.as_str().and_then(when::count))
            })
            .or_else(|| repeat_words.as_deref().and_then(when::count))
            .or_else(|| until_words.as_deref().and_then(when::count))
            .filter(|n| *n > 0);
        let mut stop_when = text(input, &["stop_when", "stop_if", "done_when"]);
        let end_at = until_words
            .as_deref()
            .filter(|_| window.is_none())
            .and_then(|w| {
                if when::count(w).is_some() {
                    return None;
                }
                let end = when::end_of(w, &clock, at, start_at.unwrap_or(at));
                if end.is_none() && stop_when.is_none() && !when::says_done(w) {
                    stop_when = Some(w.to_owned());
                }
                end
            });
        let span = |args: &mut Map<String, Value>| {
            if let Some(t) = start_at {
                args.insert("start_at".into(), json!(t));
            }
            if let Some(t) = end_at {
                args.insert("end_at".into(), json!(t));
            }
            if let Some(n) = runs {
                args.insert("runs".into(), json!(n));
            }
            if let Some(w) = &stop_when {
                args.insert("stop_when".into(), json!(w));
            }
        };
        let mut act = word(input, &["action", "do", "op"]).and_then(|w| act_of(&w));
        let mut kind = word(input, &["type", "kind_of", "category"]).and_then(|w| kind_of(&w));
        if word(input, &["type"]).as_deref() == Some("alarm")
            || word(input, &["action"]).as_deref() == Some("ring")
        {
            // "alarm" as a type or action means it rings.
        }
        let ring = input["ring"].as_bool().unwrap_or(false)
            || input["alarm"].as_bool().unwrap_or(false)
            || matches!(word(input, &["type"]).as_deref(), Some("alarm" | "wake_up"));
        if word(input, &["action"]).as_deref() == Some("paid") {
            kind = kind.or(Some(Kind::Bill));
        }
        // What the call holds says what it is when the model didn't.
        let repeat = repeat_words
            .as_deref()
            .and_then(when::every)
            .or_else(|| when_words.as_deref().and_then(when::every))
            .or(person_repeat)
            .filter(|_| window.is_none());
        if act.is_none() {
            act = Some(
                if item_id.is_some() && words.is_none() && when_words.is_none() {
                    Act::Done
                } else if words.is_some() || when_words.is_some() || prompt.is_some() {
                    Act::Add
                } else {
                    Act::List
                },
            );
        }
        let act = act.unwrap_or(Act::List);
        // Anything that repeats is a routine; anything once is a reminder.
        let repeats = repeat.is_some() || !times.is_empty() || !days.is_empty();
        let kind = match (act, kind) {
            (Act::Add, None | Some(Kind::Reminder | Kind::Routine))
                if repeats || prompt.is_some() =>
            {
                Some(Kind::Routine)
            }
            (Act::Add, Some(Kind::Routine)) => Some(Kind::Reminder),
            (Act::Add, None) => Some(if input.get("amount").is_some() {
                Kind::Bill
            } else if input.get("number").is_some() || input.get("pnr").is_some() {
                Kind::Trip
            } else if input.get("place").is_some() {
                Kind::Task
            } else {
                Kind::Reminder
            }),
            (_, k) => k,
        };
        let said_once = matches!(
            word(input, &["type"]).as_deref().and_then(kind_of),
            Some(Kind::Routine)
        ) && act == Act::Add
            && kind == Some(Kind::Reminder);
        let said_routine = matches!(
            word(input, &["type"]).as_deref().and_then(kind_of),
            Some(Kind::Reminder)
        ) && kind == Some(Kind::Routine);

        let narrow = |name: &str, args: Value| call(id, name, args);
        let mut run = |calls: Vec<ToolCall>, kit: &mut Toolkit| -> (ToolResult, Vec<ToolCall>) {
            let outs = calls
                .iter()
                .map(|c| self.run_tool(c, kit, host, clients))
                .collect();
            (join(id, outs), calls)
        };
        let local = |t: i64| format!("{} {}", clock.day(t), clock.hm(t));

        // "Order at 2 and call me for the OTP" asks Mira to do it then, not
        // to ring: a weak model sets an alarm. Steer it once to a run.
        if act == Act::Add
            && kind == Some(Kind::Reminder)
            && !kit.steered
            && wants_done_later(&kit.asked)
        {
            kit.steered = true;
            return (
                fix(
                    id,
                    "Nothing was set. They asked you to do this yourself at that time, not to be \
                     reminded. Add a routine instead: `kind` agent, `count` 1, `when` the time, \
                     `prompt` the work to yourself (like \"Order a medium Farmhouse pizza on \
                     Domino's to their saved address; fill the cart and stop at Pay for their \
                     tap; any OTP is theirs to type\"). An alarm or reminder only rings, and \
                     you can't call them: RAIN's notification reaches them.",
                ),
                vec![],
            );
        }
        match (act, kind) {
            (Act::Add, Some(Kind::Reminder)) => {
                let Some(text) = words else {
                    return (
                        fix(id, "schedule add needs `text`: what to remind them of."),
                        vec![],
                    );
                };
                let due = match when_words.as_deref() {
                    None => when::parse("", &clock, at),
                    Some(w) => when::parse(w, &clock, at),
                };
                let Some(due) = due else {
                    return (
                        fix(
                            id,
                            &format!(
                                "Couldn't read the time \"{}\". Write it like \"tomorrow 9am\", \"in 20 min\" or \"2026-12-20 18:00\".",
                                when_words.unwrap_or_default()
                            ),
                        ),
                        vec![],
                    );
                };
                if due <= at {
                    return (
                        fix(id, &format!("{} has already passed.", clock.local(due))),
                        vec![],
                    );
                }
                let mut calls = vec![];
                if ring && due - at <= 24 * 3600 {
                    calls.push(narrow(
                        "set_alarm",
                        json!({ "at": local(due), "label": text }),
                    ));
                } else {
                    calls.push(narrow(
                        "set_reminder",
                        json!({ "text": text, "at": local(due) }),
                    ));
                }
                let (mut out, calls) = run(calls, kit);
                if said_once && !out.is_error {
                    out.content
                        .push_str(" It happens once, so it's a reminder, not a routine.");
                }
                if ring && due - at > 24 * 3600 && !out.is_error {
                    out.content.push_str(
                        " It's more than 24 hours away, so it's a notification, not a ringing alarm: tell them.",
                    );
                }
                (out, calls)
            }
            (Act::Add, Some(Kind::Routine)) => {
                // Which kind: what the call says; else a plain nudge only
                // says its line (notify), and anything else is work (agent).
                let asked = word(input, &["kind", "routine_kind", "does"])
                    .and_then(|w| crate::RoutineKind::parse(&w));
                let notify = match asked {
                    Some(k) => k == crate::RoutineKind::Notify,
                    None => {
                        stop_when.is_none()
                            && prompt
                                .as_deref()
                                .is_none_or(|p| crate::nudge_line(p).is_some())
                    }
                };
                let prompt = if asked == Some(crate::RoutineKind::Agent) {
                    prompt.or_else(|| words.clone())
                } else {
                    prompt
                };
                // A notify routine's line: what they see each time.
                let line = if notify {
                    prompt
                        .as_deref()
                        .map(|p| crate::nudge_line(p).unwrap_or_else(|| p.trim().to_owned()))
                } else {
                    None
                };
                if !notify && let Some(work) = prompt {
                    // Work each time: a routine run by the agent.
                    let mut args = Map::new();
                    args.insert("kind".into(), json!("agent"));
                    args.insert(
                        "title".into(),
                        json!(words.clone().unwrap_or_else(|| short_title(&work))),
                    );
                    args.insert("prompt".into(), json!(work));
                    if let Some(every) = repeat {
                        args.insert("every_minutes".into(), json!(every));
                    }
                    let mut times = times;
                    if times.is_empty()
                        && let Some(w) = when_words.as_deref()
                        && let Some(t) = when::parse(w, &clock, at)
                        && repeat.is_none_or(|r| r >= 1440)
                    {
                        times.push(clock.hm(t));
                    }
                    if !times.is_empty() {
                        args.insert("times".into(), json!(times));
                    }
                    if !days.is_empty() {
                        args.insert("days".into(), json!(days));
                    }
                    if let Some(between) = input.get("between") {
                        args.insert("between".into(), between.clone());
                    }
                    if repeat.is_none() && times.is_empty() {
                        args.insert("every_minutes".into(), json!(1440));
                    }
                    span(&mut args);
                    return run(vec![narrow("add_routine", Value::Object(args))], kit);
                }
                let Some(text) = words.or_else(|| line.clone()) else {
                    return (
                        fix(
                            id,
                            "schedule add needs `text` (what to remind them of) or `prompt` (the work to do each time).",
                        ),
                        vec![],
                    );
                };
                let say = line.unwrap_or_else(|| text.clone());
                if !days.is_empty() || times.len() > 1 {
                    // Set days or several times: a notify routine says its line each time.
                    let mut args = json!({
                        "title": text,
                        "prompt": say,
                        "kind": "notify",
                        "every_minutes": 1440,
                    });
                    if !times.is_empty() {
                        args["times"] = json!(times);
                    }
                    if !days.is_empty() {
                        args["days"] = json!(days);
                    }
                    if let Some(map) = args.as_object_mut() {
                        span(map);
                    }
                    return run(vec![narrow("add_routine", args)], kit);
                }
                let every = repeat.unwrap_or(1440);
                let start_words = when_words.clone().or_else(|| times.first().cloned());
                let start = match start_words.as_deref() {
                    Some(w) => when::parse(w, &clock, at),
                    None => Some(at + i64::from(every) * 60),
                };
                let Some(start) = start else {
                    return (
                        fix(
                            id,
                            &format!(
                                "Couldn't read the start \"{}\". Write it like \"from 12 AM\" or \"tomorrow 7am\".",
                                start_words.unwrap_or_default()
                            ),
                        ),
                        vec![],
                    );
                };
                let mut note = String::new();
                let every = if every < crate::MIN_NAG_MINUTES {
                    note.push_str(&format!(
                        " The phone can ring every {} minutes at most often, so it's set to that.",
                        crate::MIN_NAG_MINUTES
                    ));
                    crate::MIN_NAG_MINUTES
                } else {
                    every
                };
                let until = match until_words.as_deref() {
                    _ if runs.is_some() => Until::At(
                        start + (i64::from(runs.unwrap_or(1)) - 1) * i64::from(every) * 60 + 1,
                    ),
                    Some(_) if end_at.is_some() => Until::At(end_at.unwrap_or(start)),
                    Some(w) => when::until(&format!("until {w}"), &clock, at, start),
                    None => when_words
                        .as_deref()
                        .map_or(Until::Never, |w| when::until(w, &clock, at, start)),
                };
                // Quick repeats with no end run until they're done.
                let until = match until {
                    Until::Never if every < 60 => Until::Done,
                    u => u,
                };
                let (end, end_words) = match until {
                    Until::Done => (
                        Some(start + when::DONE_CAP_SECS),
                        "until they say it's done".to_owned(),
                    ),
                    Until::At(t) => (Some(t), format!("until {}", clock.local(t))),
                    Until::Never => (None, "with no end".to_owned()),
                };
                match self.add_repeating(say.clone(), start, Some(every), end) {
                    Ok(r) => {
                        if let Some(host) = host {
                            host.reminders_changed();
                        }
                        let mut line = format!(
                            "Routine set: \"{}\" rings every {} from {}, {end_words} (id {}). When they say \
                             they've done it, call schedule with action done and this id: that ends it \
                             and every ring still to come.",
                            r.text,
                            assist::every(every),
                            clock.local(start),
                            r.id
                        );
                        if said_routine {
                            line.push_str(" It repeats, so it's a routine.");
                        }
                        if end.is_none() {
                            let quiet = self.nudge_settings().ok().filter(|_| every >= 60);
                            line.push_str(" They gave no end: it goes on until they say stop");
                            if let Some(q) = quiet {
                                line.push_str(&format!(
                                    ", with no rings in their quiet hours ({} to {})",
                                    q.quiet_from, q.quiet_to
                                ));
                            }
                            line.push_str(". Name no end time in your reply.");
                        }
                        if dropped_end {
                            line.push_str(
                                " They named no end, so the end in your call was left out.",
                            );
                        }
                        line.push_str(&note);
                        (ok(id, line), vec![])
                    }
                    Err(err) => (fix(id, &plain(err)), vec![]),
                }
            }
            (Act::Add, Some(Kind::Task)) => {
                let Some(title) = words else {
                    return (
                        fix(
                            id,
                            "schedule add needs `text`: the task, starting with a verb.",
                        ),
                        vec![],
                    );
                };
                let mut args = json!({ "title": title });
                if let Some(w) = when_words.as_deref() {
                    match when::parse(w, &clock, at) {
                        Some(t) => args["due"] = json!(local(t)),
                        None if clock.is_day(w) => args["due"] = json!(w),
                        None => {}
                    }
                }
                for key in ["place", "notes"] {
                    if let Some(v) = text(input, &[key]) {
                        args[key] = json!(v);
                    }
                }
                run(vec![narrow("add_task", args)], kit)
            }
            (Act::Add, Some(Kind::Bill)) => {
                let Some(name) = words else {
                    return (
                        fix(
                            id,
                            "schedule add for a bill needs `text`: who gets paid, like Airtel.",
                        ),
                        vec![],
                    );
                };
                let Some(day) = when_words.as_deref().and_then(|w| day_of(w, &clock, at)) else {
                    return (
                        fix(
                            id,
                            "schedule add for a bill needs `when`: the due or renewal day.",
                        ),
                        vec![],
                    );
                };
                let mut args = json!({ "name": name, "day": day });
                if let Some(amount) = input.get("amount").and_then(number) {
                    args["amount"] = json!(amount);
                }
                if let Some(k) = text(input, &["kind"]) {
                    args["kind"] = json!(k.to_lowercase());
                }
                run(vec![narrow("save_bill", args)], kit)
            }
            (Act::Add, Some(Kind::Trip)) => {
                let mut args = without(input, &["action", "type", "when", "text", "id"]);
                if let Some(day) = when_words.as_deref().and_then(|w| day_of(w, &clock, at)) {
                    args["day"] = json!(day);
                    if let Some(t) = when_words
                        .as_deref()
                        .and_then(|w| when::parse(w, &clock, at))
                        && args.get("departs").is_none()
                        && when_words.as_deref().is_some_and(|w| {
                            w.chars().any(|c| c.is_ascii_digit()) && w.contains([':', 'm'])
                        })
                    {
                        args["departs"] = json!(clock.hm(t));
                    }
                }
                if args.get("mode").is_none() {
                    let number = text(input, &["number"]).unwrap_or_default();
                    let flight = number.chars().any(|c| c.is_ascii_alphabetic());
                    args["mode"] = json!(if flight { "flight" } else { "train" });
                }
                for key in ["number", "from", "to", "day"] {
                    if args.get(key).is_none() {
                        return (
                            fix(id, &format!("schedule add for a trip needs `{key}`.")),
                            vec![],
                        );
                    }
                }
                run(vec![narrow("save_trip", args)], kit)
            }
            (Act::Add, Some(Kind::Event)) => (
                fix(
                    id,
                    "Calendar events can be read but not added. Set a reminder instead (type reminder).",
                ),
                vec![],
            ),
            (Act::List, kind) => self.schedule_list(id, kind, input, kit, host, clients),
            (Act::Change, kind) => {
                let Some(item) = item_id else {
                    return (
                        fix(
                            id,
                            "schedule change needs the item's `id`; list first to find it.",
                        ),
                        vec![],
                    );
                };
                if self.reminder_row(&item).is_some() {
                    return self.change_reminder(
                        id,
                        &item,
                        words,
                        when_words,
                        repeat,
                        until_words.as_deref(),
                        host,
                    );
                }
                match kind {
                    Some(Kind::Bill) => run(
                        vec![narrow(
                            "save_bill",
                            without(input, &["action", "type", "id"]),
                        )],
                        kit,
                    ),
                    Some(Kind::Trip) => run(
                        vec![narrow(
                            "save_trip",
                            without(input, &["action", "type", "id"]),
                        )],
                        kit,
                    ),
                    Some(Kind::Task) => (
                        fix(
                            id,
                            "Tasks can't be changed; mark it done or delete it and add a new one.",
                        ),
                        vec![],
                    ),
                    _ => {
                        // A routine's own run can't change itself (see the narrow tool).
                        let pausing = word(input, &["action"]).as_deref() == Some("pause");
                        if let Err(why) = crate::routine_run_allows(&item, pausing) {
                            return (fix(id, &why), vec![]);
                        }
                        let mut args = json!({ "id": item });
                        if let Some(w) = words {
                            args["title"] = json!(w);
                        }
                        if let Some(p) = text(input, &["prompt"]) {
                            args["prompt"] = json!(p);
                        }
                        if let Some(every) = repeat {
                            args["every_minutes"] = json!(every);
                        }
                        if !times.is_empty() {
                            args["times"] = json!(times);
                        }
                        if input.get("days").is_some() {
                            args["days"] = json!(days);
                        }
                        if let Some(b) = input.get("between") {
                            args["between"] = b.clone();
                        }
                        match word(input, &["action"]).as_deref() {
                            Some("pause") => args["enabled"] = json!(false),
                            Some("resume") => args["enabled"] = json!(true),
                            _ => {
                                if let Some(e) = input.get("enabled") {
                                    args["enabled"] = e.clone();
                                }
                            }
                        }
                        let has_span = start_at.is_some()
                            || end_at.is_some()
                            || runs.is_some()
                            || stop_when.is_some();
                        let only_span = args.as_object().is_some_and(|m| m.len() == 1);
                        let (out, calls) = if only_span && has_span {
                            match self
                                .routines()
                                .map(|all| all.into_iter().find(|r| r.id == item))
                            {
                                Ok(Some(r)) => {
                                    (ok(id, format!("Routine \"{}\" changed.", r.title)), vec![])
                                }
                                _ => {
                                    return (
                                        fix(
                                            id,
                                            "There is no routine with that id. List them first.",
                                        ),
                                        vec![],
                                    );
                                }
                            }
                        } else {
                            run(vec![narrow("change_routine", args)], kit)
                        };
                        if !out.is_error && has_span {
                            let span = crate::RoutineSpan {
                                starts_at: start_at,
                                ends_at: end_at,
                                runs,
                                stop_when: stop_when.clone(),
                            };
                            if let Err(err) = self.set_routine_span(&item, &span, &clock) {
                                return (fix(id, &plain(err)), calls);
                            }
                        }
                        (out, calls)
                    }
                }
            }
            (Act::Delete | Act::Done, kind) => {
                let item = item_id.or_else(|| {
                    // "done" with no id: the one ringing repeat, or the one whose words match.
                    self.match_reminder(words.as_deref())
                });
                let done = act == Act::Done;
                if let Some(item) = item.as_deref()
                    && let Some((text, repeating)) = self.reminder_row(item)
                {
                    let result = if done && repeating {
                        self.finish_reminder(item.to_owned())
                    } else {
                        self.delete_reminder(item.to_owned())
                    };
                    if let Some(host) = host {
                        host.reminders_changed();
                    }
                    return match result {
                        Ok(()) if repeating => (
                            ok(
                                id,
                                format!(
                                    "\"{text}\" is ended: it won't ring again, and nothing more is to come."
                                ),
                            ),
                            vec![],
                        ),
                        Ok(()) => (ok(id, format!("Reminder \"{text}\" cancelled.")), vec![]),
                        Err(err) => (fix(id, &plain(err)), vec![]),
                    };
                }
                match kind {
                    Some(Kind::Bill) => {
                        let Some(name) = words.or(item) else {
                            return (fix(id, "Give the bill's name as `text`."), vec![]);
                        };
                        let mut args = json!({ "name": name });
                        if let Some(day) = when_words.as_deref().and_then(|w| day_of(w, &clock, at))
                        {
                            args["day"] = json!(day);
                        }
                        if done {
                            run(vec![narrow("mark_bill_paid", args)], kit)
                        } else {
                            (
                                fix(
                                    id,
                                    "Bills can't be deleted here; mark one paid with action done.",
                                ),
                                vec![],
                            )
                        }
                    }
                    Some(Kind::Trip) => (fix(id, "Trips can't be deleted here."), vec![]),
                    Some(Kind::Event) => (
                        fix(id, "Calendar events can be read but not changed."),
                        vec![],
                    ),
                    _ => {
                        let Some(item) = item else {
                            return (
                                fix(id, "Give the item's `id`; list first to find it."),
                                vec![],
                            );
                        };
                        if self
                            .routines()
                            .is_ok_and(|all| all.iter().any(|r| r.id == item))
                        {
                            if done {
                                return run(
                                    vec![narrow(
                                        "change_routine",
                                        json!({ "id": item, "enabled": false }),
                                    )],
                                    kit,
                                );
                            }
                            return run(vec![narrow("delete_routine", json!({ "id": item }))], kit);
                        }
                        // Tasks: done or deleted, both take it off the list.
                        run(vec![narrow("complete_task", json!({ "id": item }))], kit)
                    }
                }
            }
            (Act::Add, None) => unreachable_default(id),
        }
    }

    /// A reminder's words, and whether it repeats, by its id.
    fn reminder_row(&self, item: &str) -> Option<(String, bool)> {
        self.db()
            .query_row(
                "SELECT text, repeat_minutes IS NOT NULL FROM reminder WHERE id = ?1 AND done = 0",
                rusqlite::params![item],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
    }

    /// The repeating reminder "done" is about when no id was given: the
    /// only one ringing, or the one whose words match.
    fn match_reminder(&self, words: Option<&str>) -> Option<String> {
        let live: Vec<crate::Reminder> = self
            .reminders()
            .ok()?
            .into_iter()
            .filter(|r| r.every_minutes.is_some())
            .collect();
        if let Some(words) = words {
            let w = words.to_lowercase();
            let hits: Vec<&crate::Reminder> = live
                .iter()
                .filter(|r| {
                    let t = r.text.to_lowercase();
                    t.contains(&w) || w.contains(&t)
                })
                .collect();
            if hits.len() == 1 {
                return Some(hits[0].id.clone());
            }
        }
        (live.len() == 1).then(|| live[0].id.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn change_reminder(
        &self,
        id: &str,
        item: &str,
        words: Option<String>,
        when_words: Option<String>,
        repeat: Option<u32>,
        until_words: Option<&str>,
        host: Option<&dyn ToolHost>,
    ) -> (ToolResult, Vec<ToolCall>) {
        let clock = self.clock();
        let at = self.now();
        let row: Option<(String, i64, Option<u32>, Option<i64>)> = self
            .db()
            .query_row(
                "SELECT text, due_at, repeat_minutes, repeat_until FROM reminder WHERE id = ?1",
                rusqlite::params![item],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        let Some((old_text, old_due, old_every, old_until)) = row else {
            return (fix(id, "There's no reminder with that id."), vec![]);
        };
        let text = words.unwrap_or(old_text);
        let due = match when_words.as_deref() {
            Some(w) => match when::parse(w, &clock, at) {
                Some(t) => t,
                None => return (fix(id, &format!("Couldn't read the time \"{w}\".")), vec![]),
            },
            None if old_due > at => old_due,
            None => self
                .reminders()
                .ok()
                .and_then(|all| all.into_iter().find(|r| r.id == item))
                .map_or(at + 3600, |r| r.due_at),
        };
        let every = repeat.or(old_every);
        let until = match until_words {
            Some(w) => match when::until(&format!("until {w}"), &clock, at, due) {
                Until::Done => Some(due + when::DONE_CAP_SECS),
                Until::At(t) => Some(t),
                Until::Never => None,
            },
            None => old_until.map(|u| u.max(due + 3600)),
        };
        let added =
            self.add_repeating(text, due, every, if every.is_some() { until } else { None });
        match added {
            Ok(r) => {
                let _ = self.delete_reminder(item.to_owned());
                if let Some(host) = host {
                    host.reminders_changed();
                }
                let repeat_line = every.map_or(String::new(), |e| {
                    format!(", then every {}", assist::every(e))
                });
                (
                    ok(
                        id,
                        format!(
                            "Changed: \"{}\" at {}{repeat_line} (new id {}).",
                            r.text,
                            clock.local(r.due_at),
                            r.id
                        ),
                    ),
                    vec![],
                )
            }
            Err(err) => (fix(id, &plain(err)), vec![]),
        }
    }

    fn schedule_list(
        &self,
        id: &str,
        kind: Option<Kind>,
        input: &Value,
        kit: &mut Toolkit,
        host: Option<&dyn ToolHost>,
        clients: &mut HashMap<String, mcp::Client>,
    ) -> (ToolResult, Vec<ToolCall>) {
        let clock = self.clock();
        let at = self.now();
        let from = text(input, &["from", "when", "day", "date"])
            .and_then(|w| day_start(&w, &clock, at))
            .unwrap_or(at);
        let to = text(input, &["to", "until"])
            .and_then(|w| day_start(&w, &clock, at))
            .map(|t| t + 86_400)
            .unwrap_or(from.max(at) + LIST_DAYS * 86_400);
        let has_routines = kit.tools.iter().any(|t| t.name == "list_routines");
        let has_events = kit.tools.iter().any(|t| t.name == "list_events");
        let mut parts: Vec<String> = Vec::new();
        let mut calls = Vec::new();
        let want = |k: Kind| kind.is_none_or(|w| w == k);
        if want(Kind::Reminder) || want(Kind::Routine) {
            let all = self.reminders().unwrap_or_default();
            let (repeating, once): (Vec<_>, Vec<_>) =
                all.into_iter().partition(|r| r.every_minutes.is_some());
            if want(Kind::Reminder) {
                let lines: Vec<String> = once
                    .iter()
                    .filter(|r| r.due_at >= from && r.due_at < to)
                    .take(LIST_MAX)
                    .map(|r| format!("- {}: {} (id {})", clock.local(r.due_at), r.text, r.id))
                    .collect();
                parts.push(if lines.is_empty() {
                    "Reminders: none in these days.".into()
                } else {
                    format!("Reminders:\n{}", lines.join("\n"))
                });
            }
            if want(Kind::Routine) {
                let mut lines: Vec<String> = repeating
                    .iter()
                    .take(LIST_MAX)
                    .map(|r| {
                        format!(
                            "- \"{}\" rings every {}, next {} (id {})",
                            r.text,
                            assist::every(r.every_minutes.unwrap_or(0)),
                            clock.local(r.due_at),
                            r.id
                        )
                    })
                    .collect();
                if has_routines {
                    let c = call(id, "list_routines", json!({}));
                    let out = self.run_tool(&c, kit, host, clients);
                    calls.push(c);
                    if !out.content.starts_with("No routines") {
                        lines.push(out.content);
                    }
                }
                parts.push(if lines.is_empty() {
                    "Routines: none.".into()
                } else {
                    format!("Routines:\n{}", lines.join("\n"))
                });
            }
        }
        let mut narrow = |name: &str, args: Value, label: &str, kit: &mut Toolkit| {
            if kit.tools.iter().any(|t| t.name == name) {
                let c = call(id, name, args);
                let out = self.run_tool(&c, kit, host, clients);
                calls.push(c);
                parts.push(format!("{label}:\n{}", out.content));
            }
        };
        if want(Kind::Task) {
            narrow("list_tasks", json!({}), "Tasks", kit);
        }
        if want(Kind::Bill) {
            narrow("upcoming_bills", json!({}), "Bills", kit);
        }
        if want(Kind::Trip) {
            narrow("upcoming_trips", json!({}), "Trips", kit);
        }
        if kind == Some(Kind::Event) || (kind.is_none() && has_events) {
            narrow(
                "list_events",
                json!({ "from": clock.day(from), "to": clock.day(to - 1) }),
                "Calendar",
                kit,
            );
        }
        if parts.is_empty() {
            return (fix(id, "Nothing of that type can be listed here."), calls);
        }
        let head = format!(
            "From {} to {}:",
            clock.date_line(&clock.day(from)),
            clock.date_line(&clock.day(to - 1))
        );
        (ok(id, format!("{head}\n\n{}", parts.join("\n\n"))), calls)
    }
}

fn unreachable_default(id: &str) -> (ToolResult, Vec<ToolCall>) {
    (
        fix(
            id,
            "Say what to add with `type`: reminder, routine, task, bill or trip.",
        ),
        vec![],
    )
}

fn short_title(work: &str) -> String {
    let first = work.split(['.', '\n']).next().unwrap_or(work).trim();
    first.chars().take(40).collect()
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| {
        v.as_str()?
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect::<String>()
            .parse()
            .ok()
    })
}

/// The one date a note's words name, like "9 March", "Feb 14th" or
/// "5 Feb 2027", as YYYY-MM-DD. With no year it's the next such day from
/// `today` (YYYY-MM-DD). None when there's no date or more than one.
pub(crate) fn day_in_words(words: &str, today: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let month_of = |w: &str| -> Option<u32> {
        let w = w.trim_end_matches('.');
        if w.len() < 3 {
            return None;
        }
        let i = MONTHS.iter().position(|m| w.starts_with(m))?;
        // "march" yes, "mayor" no: the word is the month or its start.
        let full = [
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ][i];
        (full.starts_with(w) || w == "sept").then_some(i as u32 + 1)
    };
    let num = |w: &str| -> Option<u32> {
        let d = w
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .trim_end_matches(',');
        let n: u32 = d.parse().ok()?;
        let rest = &w[d.len()..].trim_end_matches(',');
        (["", "st", "nd", "rd", "th"].contains(rest)).then_some(n)
    };
    let year = |w: Option<&&str>| -> Option<i32> {
        let y: i32 = w?.trim_end_matches([',', '.']).parse().ok()?;
        (2000..2100).contains(&y).then_some(y)
    };
    let lower = words.to_lowercase();
    let toks: Vec<&str> = lower.split_whitespace().collect();
    let mut found: Vec<(u32, u32, Option<i32>)> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let Some(m) = month_of(t) else { continue };
        let before = i
            .checked_sub(1)
            .and_then(|j| toks.get(j))
            .and_then(|w| num(w));
        let after = toks.get(i + 1).and_then(|w| num(w));
        match (before, after) {
            (Some(d), _) if (1..=31).contains(&d) => found.push((m, d, year(toks.get(i + 1)))),
            (_, Some(d)) if (1..=31).contains(&d) => found.push((m, d, year(toks.get(i + 2)))),
            _ => {}
        }
    }
    found.dedup();
    let [(m, d, y)] = found.as_slice() else {
        return None;
    };
    let (ty, tm, td): (i32, u32, u32) = {
        let mut p = today.split('-');
        (
            p.next()?.parse().ok()?,
            p.next()?.parse().ok()?,
            p.next()?.parse().ok()?,
        )
    };
    let y = y.unwrap_or(if (*m, *d) >= (tm, td) { ty } else { ty + 1 });
    let day = format!("{y:04}-{m:02}-{d:02}");
    crate::dates::parse_day(&day).map(|ymd| ymd.day())
}

/// A day in words as YYYY-MM-DD.
fn day_of(words: &str, clock: &Clock, at: i64) -> Option<String> {
    if clock.is_day(words) {
        return Some(words.trim().to_owned());
    }
    when::parse(words, clock, at).map(|t| clock.day(t))
}

/// When a day in words starts.
fn day_start(words: &str, clock: &Clock, at: i64) -> Option<i64> {
    let day = if clock.is_day(words) {
        words.trim().to_owned()
    } else {
        let lower = words.trim().to_lowercase();
        if lower == "today" || lower == "now" {
            clock.day(at)
        } else {
            clock.day(when::parse(words, clock, at)?)
        }
    };
    clock.day_start(&day)
}

fn plain(err: RainError) -> String {
    match err {
        RainError::InvalidInput { reason } => reason,
        other => other.to_string(),
    }
}

/// One result for several narrow calls.
fn join(id: &str, outs: Vec<ToolResult>) -> ToolResult {
    if outs.len() == 1 {
        let mut out = outs
            .into_iter()
            .next()
            .unwrap_or_else(|| ok(id, String::new()));
        out.call_id = id.to_owned();
        return out;
    }
    let is_error = !outs.is_empty() && outs.iter().all(|o| o.is_error);
    ToolResult {
        call_id: id.to_owned(),
        content: outs
            .into_iter()
            .map(|o| o.content)
            .collect::<Vec<_>>()
            .join("\n\n"),
        is_error,
    }
}

fn browser_call(id: &str, input: &Value) -> Result<ToolCall, String> {
    let act = word(input, &["action", "do"]).unwrap_or_else(|| {
        if input.get("url").is_some() {
            "open"
        } else if input.get("ref").is_some()
            && input.get("text").is_some()
            && input.get("order").is_none()
        {
            "type"
        } else if input.get("ref").is_some() || input.get("text").is_some() {
            "tap"
        } else {
            "read"
        }
        .into()
    });
    let name = match act.as_str() {
        "open" | "go" | "goto" | "visit" | "navigate" | "load" => "browser_open",
        "read" | "look" | "refresh" | "see" | "snapshot" | "get" => "browser_read",
        "tap" | "click" | "press" | "select" | "choose" | "pick" => "browser_tap",
        "type" | "fill" | "enter" | "input" | "write" | "search" => "browser_type",
        "scroll" | "scroll_down" | "down" => "browser_scroll",
        "scroll_up" | "up" => {
            return Ok(call(id, "browser_scroll", json!({ "direction": "up" })));
        }
        "back" | "go_back" | "return" => "browser_back",
        "show" | "watch" | "display" => "browser_show",
        "close" | "hide" | "done" | "exit" => "browser_close",
        "secret" | "password" | "code" | "otp" => "browser_secret",
        other => {
            return Err(format!(
                "browser has no action \"{other}\": use open, read, tap, type, scroll, back, show or close."
            ));
        }
    };
    let args = without(input, &["action", "do"]);
    if name == "browser_open" && text(input, &["url"]).is_none() {
        return Err("browser open needs `url`.".into());
    }
    if name == "browser_type" && (text(input, &["ref"]).is_none() || input.get("text").is_none()) {
        return Err("browser type needs `ref` (the box) and `text`.".into());
    }
    Ok(call(id, name, args))
}

fn document_call(id: &str, input: &Value) -> Result<ToolCall, String> {
    const PDF: [&str; 9] = [
        "keep_pages",
        "delete_pages",
        "rotate",
        "merge",
        "add_text",
        "page_numbers",
        "read_form",
        "fill_form",
        "read_text",
    ];
    let act = word(input, &["action", "do"]).unwrap_or_else(|| {
        if input.get("svg").is_some() {
            "image"
        } else if input.get("file").is_some() {
            "edit"
        } else {
            "make"
        }
        .into()
    });
    if PDF.contains(&act.as_str()) {
        let mut args = without(input, &["action", "do", "change"]);
        args["action"] = json!(act);
        return Ok(call(id, "edit_pdf", args));
    }
    match act.as_str() {
        "make" | "create" | "new" | "write" => {
            let mut args = without(input, &["action", "do"]);
            if args.get("kind").is_none() {
                args["kind"] = json!(if input.get("slides").is_some() {
                    "pptx"
                } else if input.get("sheets").is_some() {
                    "xlsx"
                } else {
                    "pdf"
                });
            }
            if args.get("title").is_none() {
                return Err("document make needs a `title`.".into());
            }
            Ok(call(id, "make_document", args))
        }
        "edit" | "change" | "pdf" | "update" => {
            let change = word(input, &["change", "edit", "pdf_action", "operation"])
                .ok_or("document edit needs `change`, like rotate or merge.")?;
            let mut args = without(
                input,
                &["action", "do", "change", "edit", "pdf_action", "operation"],
            );
            args["action"] = json!(change);
            Ok(call(id, "edit_pdf", args))
        }
        "image" | "picture" | "draw" | "png" | "svg" => {
            let mut args = without(input, &["action", "do"]);
            if args.get("title").is_none() {
                args["title"] = json!("picture");
            }
            if args.get("svg").is_none() {
                return Err("document image needs `svg`: the whole picture as SVG.".into());
            }
            Ok(call(id, "make_image", args))
        }
        other => Err(format!(
            "document has no action \"{other}\": use make, edit or image."
        )),
    }
}

fn places_call(id: &str, input: &Value) -> Result<ToolCall, String> {
    let act = word(input, &["action", "do"]).unwrap_or_else(|| {
        if input.get("stops").is_some() {
            "route"
        } else if input.get("address").is_some() {
            "save"
        } else {
            "find"
        }
        .into()
    });
    match act.as_str() {
        "find" | "search" | "near" | "nearby" | "look" => {
            let what = text(input, &["what", "query", "text", "name"])
                .ok_or("places find needs `what`: a kind of place or a name.")?;
            let mut args = json!({ "what": what });
            if let Some(limit) = input.get("limit") {
                args["limit"] = limit.clone();
            }
            Ok(call(id, "find_places", args))
        }
        "route" | "plan" | "directions" | "plan_route" | "navigate" => {
            let mut args = without(input, &["action", "do"]);
            if args.get("stops").is_none() {
                if let Some(what) = text(input, &["what", "to", "place"]) {
                    args["stops"] = json!([{ "place": what }]);
                } else {
                    return Err("places route needs `stops`.".into());
                }
            }
            Ok(call(id, "plan_route", args))
        }
        "save" | "remember" | "add" => {
            let name = text(input, &["name", "what", "text"]).ok_or("places save needs `name`.")?;
            let mut args = json!({ "name": name });
            if let Some(a) = text(input, &["address"]) {
                args["address"] = json!(a);
            }
            Ok(call(id, "save_place", args))
        }
        other => Err(format!(
            "places has no action \"{other}\": use find, route or save."
        )),
    }
}

fn messages_calls(id: &str, input: &Value, kit: &Toolkit) -> Result<Vec<ToolCall>, String> {
    let has = |name: &str| kit.tools.iter().any(|t| t.name == name);
    let source = word(input, &["source", "from", "in"]).map(|s| match s.as_str() {
        "email" | "gmail" | "mails" | "inbox" | "outlook" => "mail".to_owned(),
        "text" | "texts" | "messages" | "sms_messages" | "message" => "sms".to_owned(),
        other => other.to_owned(),
    });
    let act = word(input, &["action", "do"]).unwrap_or_else(|| {
        if input.get("id").is_some() {
            "read"
        } else if input.get("period").is_some() {
            "spend"
        } else {
            "search"
        }
        .into()
    });
    let pass = |keys: &[&str]| -> Value {
        let mut map = Map::new();
        for k in keys {
            if let Some(v) = input.get(*k).filter(|v| !v.is_null()) {
                map.insert((*k).to_owned(), v.clone());
            }
        }
        Value::Object(map)
    };
    match act.as_str() {
        "search" | "find" | "list" | "look" | "check" => {
            let mut calls = vec![];
            let mut args = pass(&["query", "days"]);
            if args.get("query").is_none()
                && let Some(q) = text(input, &["text", "words"])
            {
                args["query"] = json!(q);
            }
            let mail = has("search_mail") && source.as_deref() != Some("sms");
            let sms = has("search_texts") && source.as_deref() != Some("mail");
            if mail {
                calls.push(call(id, "search_mail", args.clone()));
            }
            if sms {
                let mut a = args.clone();
                if let Some(g) = input.get("group") {
                    a["group"] = g.clone();
                }
                calls.push(call(id, "search_texts", a));
            }
            if calls.is_empty() {
                return Err("That source isn't connected.".into());
            }
            Ok(calls)
        }
        "read" | "open" | "get" => {
            if !has("read_mail") {
                return Err("Texts come whole in a search; there's nothing more to read.".into());
            }
            let mid = text(input, &["id", "ref"])
                .ok_or("messages read needs the mail's `id` from a search.")?;
            Ok(vec![call(id, "read_mail", json!({ "id": mid }))])
        }
        "spend" | "spending" | "spent" | "money" | "summary" => {
            if !has("spend_summary") {
                return Err("Spending comes from bank texts, and texts aren't connected.".into());
            }
            Ok(vec![call(id, "spend_summary", pass(&["period"]))])
        }
        other => Err(format!(
            "messages has no action \"{other}\": use search, read or spend."
        )),
    }
}

/// Whether the person asked Mira to do something herself at a time
/// ("order at 2", "check the fare at 6pm and tell me"), not to be reminded.
fn wants_done_later(asked: &str) -> bool {
    let text = format!(" {} ", asked.to_lowercase());
    const REMIND: [&str; 7] = [
        "remind",
        "alarm",
        "wake me",
        " ring ",
        "nudge me",
        "notify me",
        "ping me",
    ];
    const DO: [&str; 16] = [
        " order ",
        " book ",
        " buy ",
        " recharge ",
        " renew ",
        " reserve ",
        " purchase ",
        " check ",
        " search ",
        " find ",
        " look up ",
        " compare ",
        " track ",
        " send ",
        " cancel ",
        " apply ",
    ];
    let timed = text.contains(" at ")
        || text.contains(" by ")
        || text.contains(" o'clock")
        || text.contains(" clock")
        || text.contains(" tonight")
        || text.contains(" tomorrow")
        || text.contains(" in ") && text.split_whitespace().any(|w| w.parse::<u32>().is_ok());
    timed && !REMIND.iter().any(|w| text.contains(w)) && DO.iter().any(|w| text.contains(w))
}

/// The repeat in the person's own words that this call is about: the
/// clause of their message with "every hour" or "daily" that shares a word
/// with what's being scheduled. None when they gave none.
fn person_repeat(asked: &str, about: Option<&str>) -> Option<u32> {
    let about = about?;
    if asked.trim().is_empty() {
        return None;
    }
    const SKIP: [&str; 12] = [
        "remind", "reminder", "every", "time", "please", "from", "with", "that", "this", "them",
        "your", "about",
    ];
    let content = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 4 && !SKIP.contains(w))
            .map(str::to_owned)
            .collect()
    };
    let wanted = content(about);
    asked
        .split(['.', ';', '\n', ','])
        .flat_map(|c| c.split(" and "))
        .filter_map(|clause| {
            let words = clause.split_whitespace().collect::<Vec<_>>();
            // "every hour" anywhere in the clause, read on its own.
            let every = (0..words.len()).find_map(|i| {
                let w = words[i].to_lowercase();
                if matches!(w.as_str(), "every" | "each") {
                    when::every(&words[i..(i + 3).min(words.len())].join(" "))
                } else if matches!(w.as_str(), "hourly" | "daily" | "weekly") {
                    when::every(&w)
                } else {
                    None
                }
            })?;
            let shared = content(clause).iter().any(|w| wanted.contains(w));
            shared.then_some(every)
        })
        .next()
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_repeat_between_two_clock_times_is_set_times_each_day() {
        assert_eq!(bare_clock("21:00"), Some(21 * 60));
        assert_eq!(bare_clock("9 PM"), Some(21 * 60));
        assert_eq!(bare_clock("9:30am"), Some(9 * 60 + 30));
        assert_eq!(bare_clock("12 AM"), Some(0));
        assert_eq!(bare_clock("tomorrow 9 PM"), None);
        let times = daily_window(Some(120), Some("09:00".into()), Some("21:00")).expect("window");
        assert_eq!(times.len(), 7);
        assert_eq!(times[0], "09:00");
        assert_eq!(times[6], "21:00");
        assert_eq!(
            daily_window(Some(120), Some("9 PM".into()), Some("9 AM")),
            None
        );
        assert_eq!(
            daily_window(Some(1440), Some("09:00".into()), Some("21:00")),
            None
        );
    }

    use super::*;

    #[test]
    fn the_persons_own_repeat_and_timed_asks_are_read() {
        let water = "remind me to drink water every hour";
        assert_eq!(
            person_repeat(water, Some("Time to drink some water")),
            Some(60)
        );
        assert_eq!(person_repeat(water, None), None);
        assert_eq!(person_repeat("", Some("water")), None);
        // Another item in the same message doesn't take the repeat.
        let two = "remind me every hour to drink water and tomorrow at 9 to call mom";
        assert_eq!(person_repeat(two, Some("Call mom")), None);
        assert_eq!(person_repeat(two, Some("Drink water")), Some(60));
        assert_eq!(
            person_repeat("take my vitamins daily", Some("Vitamins")),
            Some(1440)
        );
        assert!(wants_done_later(
            "do me a favour order at 2 clock and just call me for otp"
        ));
        assert!(wants_done_later("check the fare to Goa at 6pm and tell me"));
        assert!(!wants_done_later("remind me to order pizza at 2"));
        assert!(!wants_done_later("order a pizza"));
        assert!(!wants_done_later("set an alarm at 6 to check mail"));
    }

    fn names(tools: &[Tool]) -> Vec<String> {
        tools.iter().map(|t| t.name.clone()).collect()
    }

    fn all_inside() -> Vec<Tool> {
        let mut tools = Vec::new();
        tools.extend(assist::memory_tools());
        tools.extend(assist::task_tools());
        tools.extend(assist::reminder_tools());
        tools.extend(assist::routine_tools());
        tools.extend(assist::app_tools());
        tools.extend(crate::places::place_tools());
        tools.extend(crate::texts::text_tools());
        tools.push(crate::dues::bills_tool());
        tools.push(crate::trips::trips_tool());
        tools.extend(crate::filing::filing_tools());
        tools.push(crate::docs::make_tool());
        tools.push(crate::docs::edit_tool());
        tools.push(crate::docs::image::tool());
        tools.extend(crate::browser::browser_tools());
        tools.push(crate::video::watch_tool());
        tools.push(crate::tools::fetch_tool());
        tools.push(crate::tools::search_tool());
        tools
    }

    #[test]
    fn the_line_says_what_the_call_does() {
        let line = |name: &str, v: Value| describe(name, &v).unwrap_or_default();
        assert_eq!(
            line(
                SCHEDULE,
                json!({"action": "add", "text": "Wake up", "when": "6 am", "ring": true})
            ),
            "Setting an alarm: Wake up, 6 am"
        );
        assert_eq!(
            line(
                SCHEDULE,
                json!({"action": "add", "text": "Drink water", "repeat": "every hour"})
            ),
            "Setting a scheduled task: Drink water"
        );
        assert_eq!(
            line(SCHEDULE, json!({"action": "list", "type": "trip"})),
            "Looking at your trips"
        );
        assert_eq!(
            line(SCHEDULE, json!({"action": "list"})),
            "Looking at what's coming up"
        );
        assert_eq!(
            line(
                crate::settings::SETTINGS,
                json!({"action": "change", "key": "quiet_hours", "value": "off"})
            ),
            "Changing quiet hours"
        );
        assert_eq!(
            line(MEMORY, json!({"action": "add", "text": "x"})),
            "Saving to memory"
        );
        assert!(describe(BROWSER, &json!({"action": "open"})).is_none());
    }

    #[test]
    fn a_date_in_a_notes_words_becomes_its_day() {
        let today = "2026-12-16";
        assert_eq!(
            day_in_words("Mom's birthday is 9 March", today).as_deref(),
            Some("2027-03-09")
        );
        assert_eq!(
            day_in_words("anniversary feb 14th", today).as_deref(),
            Some("2027-02-14")
        );
        assert_eq!(
            day_in_words("Car insurance expires 5 February 2027; renew before", today).as_deref(),
            Some("2027-02-05")
        );
        assert_eq!(
            day_in_words("wedding on dec 20 in vizag", today).as_deref(),
            Some("2026-12-20")
        );
        assert_eq!(day_in_words("likes may flowers", today), None);
        assert_eq!(day_in_words("3 jan and 9 march", today), None);
        assert_eq!(day_in_words("the mayor visits", today), None);
    }

    #[test]
    fn the_model_sees_a_few_broad_tools() {
        let inside = all_inside();
        let offered = offer(&inside);
        assert_eq!(
            names(&offered),
            [
                "browser",
                "schedule",
                "memory",
                "document",
                "places",
                "messages",
                "settings",
                "connections",
                "notebook",
                "browser_secret",
                "watch_video",
                "fetch_page",
                "web_search"
            ]
        );
        // Every narrow tool is either offered or stands behind a broad one.
        for t in &inside {
            assert!(
                offered.iter().any(|o| o.name == t.name) || INSIDE.contains(&t.name.as_str()),
                "{} is lost",
                t.name
            );
        }
        // The same tools give the same offer, byte for byte.
        let again = offer(&inside);
        assert_eq!(
            serde_json::to_string(&names(&again)).ok(),
            serde_json::to_string(&names(&offered)).ok()
        );
        for (a, b) in again.iter().zip(&offered) {
            assert_eq!(a.description, b.description);
            assert_eq!(a.input_schema, b.input_schema);
        }
    }

    #[test]
    fn browser_actions_and_their_other_words() {
        let c = browser_call("1", &json!({"action": "click", "ref": "e4"})).expect("tap");
        assert_eq!(
            (c.name.as_str(), &c.input),
            ("browser_tap", &json!({"ref": "e4"}))
        );
        let c = browser_call("1", &json!({"url": "https://example.com"})).expect("open");
        assert_eq!(c.name, "browser_open");
        let c = browser_call("1", &json!({"action": "scroll_up"})).expect("up");
        assert_eq!(c.input, json!({"direction": "up"}));
        let c = browser_call("1", &json!({"ref": "e2", "text": "Delhi"})).expect("type");
        assert_eq!(c.name, "browser_type");
        assert!(browser_call("1", &json!({"action": "open"})).is_err());
        assert!(browser_call("1", &json!({"action": "fly"})).is_err());
    }

    #[test]
    fn documents_and_places_map_to_their_tools() {
        let c = document_call(
            "1",
            &json!({"action": "rotate", "file": "a.pdf", "degrees": 90}),
        )
        .expect("pdf");
        assert_eq!(c.name, "edit_pdf");
        assert_eq!(c.input["action"], "rotate");
        let c = document_call(
            "1",
            &json!({"action": "edit", "change": "merge", "file": "a.pdf"}),
        )
        .expect("merge");
        assert_eq!(c.input["action"], "merge");
        let c = document_call("1", &json!({"title": "Deck", "slides": []})).expect("make");
        assert_eq!(
            (c.name.as_str(), c.input["kind"].as_str()),
            ("make_document", Some("pptx"))
        );
        assert!(document_call("1", &json!({"action": "make"})).is_err());
        let c = places_call("1", &json!({"action": "near", "query": "pharmacy"})).expect("find");
        assert_eq!(
            (c.name.as_str(), &c.input),
            ("find_places", &json!({"what": "pharmacy"}))
        );
        let c = places_call("1", &json!({"action": "route", "to": "work"})).expect("route");
        assert_eq!(c.input["stops"], json!([{"place": "work"}]));
    }

    #[test]
    fn kinds_and_actions_take_other_words() {
        assert_eq!(kind_of("reminders"), Some(Kind::Reminder));
        assert_eq!(kind_of("alarm"), Some(Kind::Reminder));
        assert_eq!(kind_of("recurring"), Some(Kind::Routine));
        assert_eq!(kind_of("todo"), Some(Kind::Task));
        assert_eq!(kind_of("flights"), Some(Kind::Trip));
        assert_eq!(act_of("set"), Some(Act::Add));
        assert_eq!(act_of("cancel"), Some(Act::Delete));
        assert_eq!(act_of("finished"), Some(Act::Done));
        assert_eq!(act_of("reschedule"), Some(Act::Change));
    }
}
