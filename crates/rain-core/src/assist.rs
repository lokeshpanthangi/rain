//! RAIN's own tools: reminders, routines and memory, all kept on the phone.
//!
//! The model works in the person's local time, written as plain
//! `YYYY-MM-DD HH:MM`, so it never does time-zone sums itself. The app tells
//! the core the zone and its offset with `RainCore::set_clock`; this file
//! turns local times into Unix seconds and back.

use rain_llm::Tool;
use serde_json::json;

pub(crate) const SET_REMINDER: &str = "set_reminder";
pub(crate) const LIST_REMINDERS: &str = "list_reminders";
pub(crate) const CANCEL_REMINDER: &str = "cancel_reminder";
pub(crate) const ADD_ROUTINE: &str = "add_routine";
pub(crate) const LIST_ROUTINES: &str = "list_routines";
pub(crate) const REMEMBER: &str = "remember";
pub(crate) const SEARCH_MEMORY: &str = "search_memory";

/// Where the person is: a zone name for the model to read, and the offset
/// from UTC that the phone uses now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Clock {
    pub zone: String,
    pub offset_minutes: i32,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            zone: "UTC".into(),
            offset_minutes: 0,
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
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let off = self.offset_minutes.unsigned_abs();
        format!(
            "It is now {} where the person is ({}, UTC{sign}{:02}:{:02}).",
            self.local(now),
            self.zone,
            off / 60,
            off % 60
        )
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

fn tool(name: &str, description: &str, input_schema: serde_json::Value) -> Tool {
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
            "Set a reminder. The phone shows a notification with `text` at `at`, in the \
             person's local time. For a loose time pick one and say it back: morning 09:00, \
             noon 12:00, afternoon 15:00, evening 18:00, tonight 20:00.",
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
            "Add a routine: RAIN sends `prompt` to itself every `every_minutes` minutes (15 at \
             least; 1440 is daily) and the person gets the answer as a notification. The \
             person is asked to allow it first. Use it for repeating checks, not one-off \
             reminders.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "A short name, like \"Morning news\"" },
                    "prompt": { "type": "string", "description": "What to ask each time" },
                    "every_minutes": { "type": "integer", "minimum": 15 }
                },
                "required": ["title", "prompt", "every_minutes"]
            }),
        ),
        tool(LIST_ROUTINES, "List the person's routines.", no_input()),
    ]
}

pub(crate) fn memory_tools() -> Vec<Tool> {
    vec![
        tool(
            REMEMBER,
            "Save a short note to the person's memory. Use it when they ask you to remember \
             something. Notes are shown to you in every chat.",
            json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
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
    ]
}

/// Every name the built-in tools use, so connections never take one.
pub(crate) fn is_builtin(name: &str) -> bool {
    [
        SET_REMINDER,
        LIST_REMINDERS,
        CANCEL_REMINDER,
        ADD_ROUTINE,
        LIST_ROUTINES,
        REMEMBER,
        SEARCH_MEMORY,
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
        };
        assert!(
            west.now_line(0)
                .contains("Wednesday 31 December 1969, 19:00")
        );
        assert!(west.now_line(0).contains("UTC-05:00"));
    }
}
