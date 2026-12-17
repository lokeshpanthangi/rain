//! RAIN's own tools: reminders, routines and memory, all kept on the phone.
//!
//! The model works in the person's local time, written as plain
//! `YYYY-MM-DD HH:MM`, so it never does time-zone sums itself. The app tells
//! the core the zone and its offset with `RainCore::set_clock`; this file
//! turns local times into Unix seconds and back.

use rain_llm::Tool;
use serde_json::json;

pub(crate) const SET_REMINDER: &str = "set_reminder";
pub(crate) const SET_ALARM: &str = "set_alarm";
pub(crate) const LIST_REMINDERS: &str = "list_reminders";
pub(crate) const CANCEL_REMINDER: &str = "cancel_reminder";
pub(crate) const ADD_ROUTINE: &str = "add_routine";
pub(crate) const LIST_ROUTINES: &str = "list_routines";
pub(crate) const CHANGE_ROUTINE: &str = "change_routine";
pub(crate) const DELETE_ROUTINE: &str = "delete_routine";
pub(crate) const REMEMBER: &str = "remember";
pub(crate) const SEARCH_MEMORY: &str = "search_memory";
pub(crate) const UPDATE_MEMORY: &str = "update_memory";
pub(crate) const FORGET: &str = "forget";
pub(crate) const READ_ON: &str = "read_on";
pub(crate) const ADD_TASK: &str = "add_task";
pub(crate) const LIST_TASKS: &str = "list_tasks";
pub(crate) const COMPLETE_TASK: &str = "complete_task";
pub(crate) const SEARCH_MAIL: &str = "search_mail";
pub(crate) const READ_MAIL: &str = "read_mail";
pub(crate) const SEARCH_TEXTS: &str = "search_texts";
pub(crate) const SPEND_SUMMARY: &str = "spend_summary";
pub(crate) const LIST_EVENTS: &str = "list_events";
pub(crate) const UPCOMING_BILLS: &str = "upcoming_bills";
pub(crate) const UPCOMING_TRIPS: &str = "upcoming_trips";

/// Where the person is: a zone name for the model to read, and the offset
/// from UTC that the phone uses now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Clock {
    pub zone: String,
    pub offset_minutes: i32,
    /// Seconds added to "now" in the lines that tell the model the date.
    /// Always 0 on a phone; the prompt tests pin their day with it.
    pub shift_secs: i64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            zone: "UTC".into(),
            offset_minutes: 0,
            shift_secs: 0,
        }
    }
}

impl Clock {
    /// "Tuesday 15 December 2026, 09:00" in the person's time.
    pub fn local(&self, at: i64) -> String {
        let local = at + i64::from(self.offset_minutes) * 60;
        let days = local.div_euclid(86_400);
        let secs = local.rem_euclid(86_400);
        let (y, m, d) = civil_from_days(days);
        format!(
            "{} {d} {} {y}, {:02}:{:02}",
            WEEKDAYS[(days + 4).rem_euclid(7) as usize],
            MONTHS[(m - 1) as usize],
            secs / 3600,
            (secs % 3600) / 60
        )
    }

    /// The line the model reads to know when and where "now" is.
    pub fn now_line(&self, now: i64) -> String {
        let now = now + self.shift_secs;
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let off = self.offset_minutes.unsigned_abs();
        let mut line = format!(
            "It is now {} where the person is ({}, UTC{sign}{:02}:{:02}).",
            self.local(now),
            self.zone,
            off / 60,
            off % 60
        );
        // Past midnight people haven't slept yet: their "tomorrow" is the morning ahead.
        let hour = (now + i64::from(self.offset_minutes) * 60).rem_euclid(86_400) / 3600;
        if hour < 4 {
            let morning = self.local(now);
            let day = morning
                .rsplit_once(", ")
                .map_or(morning.as_str(), |(d, _)| d);
            line.push_str(&format!(
                " It is after midnight, so when they say \"tomorrow\" or \"in the morning\" they mean \
                 this coming morning, {day}, not the day after. Say the day back so they can correct it."
            ));
        }
        line
    }

    /// The note at the end of each of the person's messages: when they sent
    /// it, in their time. It is worked out from the message's own time, so
    /// an old message reads the same in every request and providers that
    /// cache the start of a request keep hitting it.
    pub fn sent_line(&self, at: i64) -> String {
        let at = at + self.shift_secs;
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let off = self.offset_minutes.unsigned_abs();
        let mut line = format!(
            "[Sent {} where the person is ({}, UTC{sign}{:02}:{:02}).",
            self.local(at),
            self.zone,
            off / 60,
            off % 60
        );
        let hour = (at + i64::from(self.offset_minutes) * 60).rem_euclid(86_400) / 3600;
        if hour < 4 {
            let morning = self.local(at);
            let day = morning
                .rsplit_once(", ")
                .map_or(morning.as_str(), |(d, _)| d);
            line.push_str(&format!(
                " It was after midnight, so \"tomorrow\" or \"in the morning\" in this message means \
                 that coming morning, {day}, not the day after. Say the day back so they can correct it."
            ));
        }
        line.push(']');
        line
    }

    /// The person's local day for `at`, as `YYYY-MM-DD`.
    pub fn day(&self, at: i64) -> String {
        let local = at + i64::from(self.offset_minutes) * 60;
        let (y, m, d) = civil_from_days(local.div_euclid(86_400));
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// Unix seconds when a local day (`YYYY-MM-DD`) starts.
    pub fn day_start(&self, day: &str) -> Option<i64> {
        self.parse(&format!("{} 00:00", day.trim()))
    }

    /// The day after `day`, or none when `day` isn't a date.
    pub fn next_day(&self, day: &str) -> Option<String> {
        self.day_start(day).map(|at| self.day(at + 86_400 + 3_600))
    }

    /// "15:30" in the person's time.
    pub fn hm(&self, at: i64) -> String {
        let secs = (at + i64::from(self.offset_minutes) * 60).rem_euclid(86_400);
        format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
    }

    /// "Tuesday, 15 December" for a local day.
    pub fn date_line(&self, day: &str) -> String {
        let Some(start) = self.day_start(day) else {
            return day.to_owned();
        };
        let days = (start + i64::from(self.offset_minutes) * 60).div_euclid(86_400);
        let (_, m, d) = civil_from_days(days);
        format!(
            "{}, {d} {}",
            WEEKDAYS[(days + 4).rem_euclid(7) as usize],
            MONTHS[(m - 1) as usize]
        )
    }

    /// The weekday's name for a local day, like "Monday".
    pub fn weekday(&self, day: &str) -> String {
        self.date_line(day)
            .split(',')
            .next()
            .unwrap_or_default()
            .to_owned()
    }

    /// "Good morning" before noon, "Good afternoon" until 17:00, then evening.
    pub fn greeting(&self, at: i64) -> &'static str {
        let hour = (at + i64::from(self.offset_minutes) * 60).rem_euclid(86_400) / 3600;
        match hour {
            4..=11 => "Good morning",
            12..=16 => "Good afternoon",
            _ => "Good evening",
        }
    }

    /// Whether `text` is a local day written `YYYY-MM-DD`.
    pub fn is_day(&self, text: &str) -> bool {
        self.day_start(text).is_some() && text.trim().len() == 10
    }

    /// Unix seconds for a local time written `YYYY-MM-DD HH:MM` (a `T`
    /// instead of the space, and seconds, are fine too).
    pub fn parse(&self, text: &str) -> Option<i64> {
        let text = text.trim();
        let (date, time) = text.split_once([' ', 'T'])?;
        let mut date = date.split('-');
        let y: i64 = date.next()?.parse().ok()?;
        let m: u32 = date.next()?.parse().ok()?;
        let d: u32 = date.next()?.parse().ok()?;
        if date.next().is_some() || !(1..=12).contains(&m) || d == 0 || d > days_in(y, m) {
            return None;
        }
        let time = time.trim().trim_end_matches('Z');
        let mut time = time.split(':');
        let h: i64 = time.next()?.parse().ok()?;
        let min: i64 = time.next()?.parse().ok()?;
        let s: i64 = match time.next() {
            Some(s) => s.split('.').next()?.parse().ok()?,
            None => 0,
        };
        if time.next().is_some() || h > 23 || min > 59 || s > 59 || h < 0 || min < 0 || s < 0 {
            return None;
        }
        let local = days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60 + s;
        Some(local - i64::from(self.offset_minutes) * 60)
    }
}

/// `2026-12-15T04:30:00Z` for Unix seconds, as web services want.
pub(crate) fn rfc3339(at: i64) -> String {
    let (y, m, d) = civil_from_days(at.div_euclid(86_400));
    let secs = at.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Unix seconds for an RFC 3339 time: `2026-12-15T10:00:00+05:30`, with
/// `Z`, fractions of a second, or no zone at all (read as UTC).
pub(crate) fn parse_rfc3339(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, rest) = text.split_once('T')?;
    let (time, offset) = if let Some(t) = rest.strip_suffix('Z') {
        (t, 0)
    } else if let Some(i) = rest.rfind(['+', '-']) {
        let (t, zone) = rest.split_at(i);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let (h, m) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
        (
            t,
            sign * (h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?),
        )
    } else {
        (rest, 0)
    };
    let utc = Clock {
        zone: "UTC".into(),
        offset_minutes: 0,
        shift_secs: 0,
    };
    Some(utc.parse(&format!("{date} {time}"))? - offset * 60)
}

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn days_in(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Howard Hinnant's civil-date algorithms: days since 1970-01-01.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// "day", "2 hours", "45 minutes": how often a routine runs.
pub(crate) fn every(minutes: u32) -> String {
    let plural = |n: u32, one: &str| {
        if n == 1 {
            one.to_string()
        } else {
            format!("{n} {one}s")
        }
    };
    if minutes.is_multiple_of(1440) {
        plural(minutes / 1440, "day")
    } else if minutes.is_multiple_of(60) {
        plural(minutes / 60, "hour")
    } else {
        plural(minutes, "minute")
    }
}

pub(crate) fn tool(name: &str, description: &str, input_schema: serde_json::Value) -> Tool {
    Tool {
        name: name.into(),
        description: description.into(),
        input_schema,
    }
}

fn no_input() -> serde_json::Value {
    json!({ "type": "object", "properties": {} })
}

/// Reminders need the phone to show a notification, so they come only when
/// the app is there to schedule it.
pub(crate) fn reminder_tools() -> Vec<Tool> {
    vec![
        tool(
            SET_REMINDER,
            "Set a one-off reminder: a notification with `text` at `at`, local time. It does no \
             work; for repeats or work, use add_routine. For a loose time pick one and say it \
             back: morning 09:00, noon 12:00, afternoon 15:00, evening 18:00, tonight 20:00.",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "What to remind them of, short, like \"Buy flowers\"" },
                    "at": { "type": "string", "description": "Local time as YYYY-MM-DD HH:MM" }
                },
                "required": ["text", "at"]
            }),
        ),
        tool(
            SET_ALARM,
            "Set a real alarm in the phone's Clock app, for waking up or whenever they say alarm. \
             Up to 24 hours ahead; for later, set a reminder and say it's a notification. Say back \
             the day and time.",
            json!({
                "type": "object",
                "properties": {
                    "at": { "type": "string", "description": "Local time as YYYY-MM-DD HH:MM" },
                    "label": { "type": "string", "description": "A short name for the alarm, like \"Wake up\"" }
                },
                "required": ["at"]
            }),
        ),
        tool(
            LIST_REMINDERS,
            "List the reminders still to come, with their ids.",
            no_input(),
        ),
        tool(
            CANCEL_REMINDER,
            "Cancel a reminder by its id (from set_reminder or list_reminders).",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
    ]
}

pub(crate) fn routine_tools() -> Vec<Tool> {
    vec![
        tool(
            ADD_ROUTINE,
            "Add a routine: at each run YOU do `prompt` with all your tools and the person gets \
             your answer as a notification. For anything that repeats and needs work, like \"check \
             my mail every 2 hours in office hours\". Schedule with `times`, or `every_minutes` \
             (15 at least) inside optional `between`, and `days`; all local time. The person is \
             asked first. Never say routines can't do this or offer a reminder instead. To change \
             one, use change_routine.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "A short name, like \"Mail check\"" },
                    "prompt": { "type": "string", "description": "What you do at each run, written as an instruction to yourself; for a notify routine, the exact line they see" },
                    "kind": { "type": "string", "enum": ["notify", "agent"], "description": "notify: each run just sends its line, no work; agent: you do the work each run. A plain nudge is notify" },
                    "every_minutes": { "type": "integer", "minimum": 15, "description": "Repeat interval; 120 is every 2 hours, 1440 daily" },
                    "times": { "type": "array", "items": { "type": "string" }, "description": "Set local times as HH:MM, like [\"08:00\", \"18:30\"]" },
                    "days": { "type": "array", "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }, "description": "Only these days; leave out for every day" },
                    "between": {
                        "type": "object",
                        "description": "Only run between these local times, like office hours",
                        "properties": { "from": { "type": "string" }, "to": { "type": "string" } }
                    }
                },
                "required": ["title", "prompt"]
            }),
        ),
        tool(
            LIST_ROUTINES,
            "List the person's routines, with their ids.",
            no_input(),
        ),
        tool(
            CHANGE_ROUTINE,
            "Change a routine: name, what it does, when it runs, or pause and resume with \
             `enabled`. Give its `id` from list_routines and only what changes. \"Also remind me \
             to stretch\" means a new `prompt` that keeps the old work too. Changing what or when \
             is asked first; pausing isn't.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "title": { "type": "string" },
                    "prompt": { "type": "string", "description": "The whole new instruction for each run" },
                    "every_minutes": { "type": "integer", "minimum": 15 },
                    "times": { "type": "array", "items": { "type": "string" }, "description": "Set local times as HH:MM; an empty list goes back to every_minutes" },
                    "days": { "type": "array", "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }, "description": "Only these days; an empty list is every day" },
                    "between": {
                        "type": "object",
                        "description": "Only run between these local times; empty strings clear it",
                        "properties": { "from": { "type": "string" }, "to": { "type": "string" } }
                    },
                    "enabled": { "type": "boolean", "description": "false pauses it, true resumes it" }
                },
                "required": ["id"]
            }),
        ),
        tool(
            DELETE_ROUTINE,
            "Delete a routine for good, by its id from list_routines. The person is asked first. \
             To stop it for a while, pause it with change_routine instead.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
    ]
}

pub(crate) fn memory_tools() -> Vec<Tool> {
    vec![
        tool(
            REMEMBER,
            "Save one thing to the person's memory, in a short line in your own words: a fact about \
             them, a person in their life, a place, a like or dislike, a habit, or a plan or event \
             with its day (a trip, a move, an exam, a birthday). Save as they tell you, and when they \
             ask you to remember something. A note that repeats or corrects one already saved \
             replaces it. Notes are shown to you in every chat.",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The note, like \"Moving from Hyderabad to Bangalore\" or \"Sister Priya lives in Pune\"" },
                    "kind": { "type": "string", "enum": ["about", "person", "place", "plan", "like", "habit", "note"] },
                    "day": { "type": "string", "description": "For a plan or event: the day it happens, YYYY-MM-DD, local" }
                },
                "required": ["text"]
            }),
        ),
        tool(
            UPDATE_MEMORY,
            "Change a saved note when what they say corrects or adds to it, by its [m…] tag.",
            json!({
                "type": "object",
                "properties": {
                    "ref": { "type": "string", "description": "The note's tag, like m12" },
                    "text": { "type": "string", "description": "The note as it should read now" },
                    "kind": { "type": "string", "enum": ["about", "person", "place", "plan", "like", "habit", "note"] },
                    "day": { "type": "string", "description": "YYYY-MM-DD, local, when it is about a day" }
                },
                "required": ["ref", "text"]
            }),
        ),
        tool(
            FORGET,
            "Forget a saved note, by its [m…] tag: when they ask, or a plan is called off.",
            json!({
                "type": "object",
                "properties": { "ref": { "type": "string", "description": "The note's tag, like m12" } },
                "required": ["ref"]
            }),
        ),
        tool(
            SEARCH_MEMORY,
            "Search the person's memory notes, including older ones you weren't shown.",
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"]
            }),
        ),
        tool(
            READ_ON,
            "Read the rest of a tool answer that was cut, by the id in its [Cut here] note.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
    ]
}

pub(crate) fn task_tools() -> Vec<Tool> {
    vec![
        tool(
            ADD_TASK,
            "Add a to-do to the person's Tasks list when they ask to note, track or remember to do \
             something. `due` is optional: YYYY-MM-DD or YYYY-MM-DD HH:MM, local. Tasks due today \
             show in their day brief.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Short, starting with a verb, like \"Pay the electricity bill\"" },
                    "due": { "type": "string", "description": "YYYY-MM-DD or YYYY-MM-DD HH:MM, local time" },
                    "notes": { "type": "string" },
                    "place": { "type": "string", "description": "The kind of place it needs, if any: supermarket, gym, pharmacy, ATM, post office, or a place's name. RAIN can nudge them when they pass one and plan a route." }
                },
                "required": ["title"]
            }),
        ),
        tool(
            LIST_TASKS,
            "List the person's open tasks (overdue, today, later and undated), with their ids.",
            no_input(),
        ),
        tool(
            COMPLETE_TASK,
            "Tick a task off as done, by its id from list_tasks or add_task.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
    ]
}

/// Read-only tools over the mail and calendars the person connected.
pub(crate) fn app_tools() -> Vec<Tool> {
    vec![
        tool(
            SEARCH_MAIL,
            "Search the person's connected mail (Gmail or Outlook): id, sender, subject, date and \
             a preview of the newest matches; empty `query` gives the newest. Pass an id to \
             read_mail to read one. Reading only; RAIN can't send mail.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to look for, like a name or a subject" },
                    "days": { "type": "integer", "minimum": 1, "maximum": 30, "description": "How far back, 7 if left out" }
                }
            }),
        ),
        tool(
            READ_MAIL,
            "Read one connected mail's whole text, by the id search_mail gave (like gmail:… \
             or outlook:…). Use it to open, read or sum up mails; no browser needed. Reading only.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        tool(
            LIST_EVENTS,
            "List events from the person's connected calendars between two local days \
             (YYYY-MM-DD, `to` included). Reading only.",
            json!({
                "type": "object",
                "properties": {
                    "from": { "type": "string" },
                    "to": { "type": "string" }
                },
                "required": ["from"]
            }),
        ),
    ]
}

/// Every name the built-in tools use, so connections never take one.
pub(crate) fn is_builtin(name: &str) -> bool {
    [
        SET_REMINDER,
        SET_ALARM,
        LIST_REMINDERS,
        CANCEL_REMINDER,
        ADD_ROUTINE,
        LIST_ROUTINES,
        CHANGE_ROUTINE,
        DELETE_ROUTINE,
        REMEMBER,
        SEARCH_MEMORY,
        UPDATE_MEMORY,
        FORGET,
        READ_ON,
        ADD_TASK,
        LIST_TASKS,
        COMPLETE_TASK,
        SEARCH_MAIL,
        READ_MAIL,
        SEARCH_TEXTS,
        SPEND_SUMMARY,
        LIST_EVENTS,
        UPCOMING_BILLS,
        UPCOMING_TRIPS,
        crate::filing::SAVE_BILL,
        crate::filing::BILL_PAID,
        crate::filing::SAVE_TRIP,
        crate::places::FIND_PLACES,
        crate::places::PLAN_ROUTE,
        crate::places::SAVE_PLACE,
    ]
    .contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn india() -> Clock {
        Clock {
            zone: "Asia/Kolkata".into(),
            offset_minutes: 330,
            shift_secs: 0,
        }
    }

    #[test]
    fn local_times_round_trip() {
        let clock = india();
        let at = clock.parse("2026-12-15 09:00").expect("parse");
        // 09:00 in India is 03:30 UTC.
        assert_eq!(at, 1_797_305_400);
        assert_eq!(clock.local(at), "Tuesday 15 December 2026, 09:00");
        assert_eq!(clock.parse("2026-12-15T09:00:00"), Some(at));
    }

    #[test]
    fn intervals_read_naturally() {
        assert_eq!(every(1440), "day");
        assert_eq!(every(2880), "2 days");
        assert_eq!(every(120), "2 hours");
        assert_eq!(every(45), "45 minutes");
    }

    #[test]
    fn bad_times_are_refused() {
        let clock = india();
        for bad in [
            "tomorrow",
            "2026-02-30 09:00",
            "2026-12-15 24:00",
            "2026-13-01 09:00",
            "2026-12-15",
        ] {
            assert_eq!(clock.parse(bad), None, "{bad}");
        }
        assert!(clock.parse("2028-02-29 10:00").is_some());
    }

    #[test]
    fn the_now_line_names_the_zone_and_offset() {
        let line = india().now_line(1_797_305_400);
        assert!(line.contains("Tuesday 15 December 2026, 09:00"), "{line}");
        assert!(line.contains("Asia/Kolkata, UTC+05:30"), "{line}");
        let west = Clock {
            zone: "America/New_York".into(),
            offset_minutes: -300,
            shift_secs: 0,
        };
        assert!(
            west.now_line(0)
                .contains("Wednesday 31 December 1969, 19:00")
        );
        assert!(west.now_line(0).contains("UTC-05:00"));
    }

    #[test]
    fn after_midnight_tomorrow_means_the_coming_morning() {
        // 01:27 on Wednesday 16 December in India.
        let late = india().now_line(1_797_305_400 + 16 * 3600 + 27 * 60);
        assert!(late.contains("01:27"), "{late}");
        assert!(
            late.contains("this coming morning, Wednesday 16 December 2026,"),
            "{late}"
        );
        // In the day, no such note.
        assert!(!india().now_line(1_797_305_400).contains("after midnight"));
    }
}
