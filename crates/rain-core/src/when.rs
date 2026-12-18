//! Plain words for a time, read by code so the model doesn't do the sums:
//! "tmrw 9", "tomorrow 9am", "6pm", "in 20 min", "from 12 AM", "noon",
//! "friday 7pm", "20 dec 9:30", "2026-12-20 09:30". And repeats: "every 5
//! minutes", "hourly", "every day", "until done", "until 2 AM".
//!
//! An hour with no AM or PM is the next one ahead ("9" at 22:00 is 9 in the
//! morning). 12 AM is midnight, so "from 12 AM" said late in the evening is
//! the midnight coming tonight. A day with no time is 9 in the morning.

use crate::assist::Clock;
use crate::dates::{self, Ymd};

/// Where the person's words start a repeat, read from `text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Until {
    /// Until they say they've done it (a day at most).
    Done,
    /// Until this time.
    At(i64),
    /// No end.
    Never,
}

/// How long a "until done" repeat keeps going if nobody says done.
pub(crate) const DONE_CAP_SECS: i64 = 24 * 3600;

/// Words that mean nothing for the time.
const FILLER: [&str; 12] = [
    "at", "on", "from", "by", "starting", "start", "the", "of", "around", "about", "this",
    "o'clock",
];

/// A time of day said in words: "9", "9am", "9:30 pm", "21:00", "noon".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Said {
    /// Minutes after midnight.
    minute: u32,
    /// True when AM or PM (or a 24-hour clock) settled the half of the day.
    settled: bool,
}

fn normalize(text: &str) -> String {
    let lower = text
        .to_lowercase()
        .replace("a.m.", "am")
        .replace("p.m.", "pm");
    lower
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "tmrw" | "tmr" | "tmw" | "tomo" | "tomorow" | "tommorow" | "tommorrow" => "tomorrow",
            "tonite" => "tonight",
            "mins" | "min" | "m" | "minute" => "minutes",
            "hrs" | "hr" | "h" | "hour" => "hours",
            "secs" | "sec" | "second" => "seconds",
            "day" => "days",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One word as a time of day, or two ("9 pm").
fn time_word(word: &str, next: Option<&str>) -> Option<(Said, bool)> {
    match word {
        "noon" | "midday" => {
            return Some((
                Said {
                    minute: 720,
                    settled: true,
                },
                false,
            ));
        }
        "midnight" => {
            return Some((
                Said {
                    minute: 0,
                    settled: true,
                },
                false,
            ));
        }
        _ => {}
    }
    let (body, mut half) = if let Some(b) = word.strip_suffix("am") {
        (b, Some(false))
    } else if let Some(b) = word.strip_suffix("pm") {
        (b, Some(true))
    } else {
        (word, None)
    };
    let mut used_next = false;
    if half.is_none() {
        match next {
            Some("am") => {
                half = Some(false);
                used_next = true;
            }
            Some("pm") => {
                half = Some(true);
                used_next = true;
            }
            _ => {}
        }
    }
    let (h, m) = match body.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        Some(_) => return None,
        None if !body.is_empty() && body.len() <= 2 && body.chars().all(|c| c.is_ascii_digit()) => {
            (body.parse::<u32>().ok()?, 0)
        }
        // "0930" or "2130", a 24-hour clock without the colon.
        None if body.len() == 4 && body.chars().all(|c| c.is_ascii_digit()) && half.is_none() => {
            (body[..2].parse().ok()?, body[2..].parse().ok()?)
        }
        None => return None,
    };
    if m >= 60 {
        return None;
    }
    let said = match half {
        Some(pm) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            // 12 AM is midnight and 12 PM is noon.
            let h = match (h, pm) {
                (12, false) => 0,
                (12, true) => 12,
                (h, true) => h + 12,
                (h, false) => h,
            };
            Said {
                minute: h * 60 + m,
                settled: true,
            }
        }
        None => {
            if h > 23 {
                return None;
            }
            // "21:00" and "0930" are clear; "9" and "9:30" could be either half.
            let settled = h == 0 || h > 12 || body.len() == 4 || body.starts_with('0');
            Said {
                minute: h * 60 + m,
                settled,
            }
        }
    };
    Some((said, used_next))
}

/// A part of the day said in words, with the time it stands for.
fn part_of_day(word: &str) -> Option<u32> {
    match word {
        "morning" => Some(9 * 60),
        "afternoon" => Some(15 * 60),
        "evening" => Some(18 * 60),
        "tonight" | "night" => Some(21 * 60),
        _ => None,
    }
}

/// A count of seconds for "in 20 minutes", "in 2 hours", "in a day".
fn after(words: &[&str]) -> Option<i64> {
    let i = words.iter().position(|w| *w == "in" || *w == "after")?;
    let rest = &words[i + 1..];
    let (n, unit) = match rest {
        ["half", "an", "hours", ..] | ["half", "hours", ..] => (0.5, "hours"),
        ["an" | "a", unit, ..] => (1.0, *unit),
        [n, unit, ..] => (n.parse::<f64>().ok()?, *unit),
        _ => return None,
    };
    let unit = match unit {
        "seconds" => 1.0,
        "minutes" => 60.0,
        "hours" => 3600.0,
        "days" => 86_400.0,
        "weeks" | "week" => 7.0 * 86_400.0,
        _ => return None,
    };
    let secs = n * unit;
    (secs > 0.0 && secs < 400.0 * 86_400.0).then(|| secs.round() as i64)
}

fn weekday_of(word: &str) -> Option<i64> {
    const NAMES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    if word.len() < 3 {
        return None;
    }
    NAMES
        .iter()
        .position(|d| {
            word.starts_with(d) && (word.len() == 3 || word.ends_with("day") || word.len() <= 5)
        })
        .map(|i| i as i64)
}

/// Monday is 0.
fn weekday(day: Ymd) -> i64 {
    (dates::ordinal(day) + 3).rem_euclid(7)
}

fn day_plus(day: Ymd, n: i64) -> Ymd {
    from_ordinal(dates::ordinal(day) + n)
}

fn from_ordinal(n: i64) -> Ymd {
    // The inverse of `dates::ordinal`.
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    Ymd { y, m, d }
}

fn at(clock: &Clock, day: Ymd, minute: u32) -> Option<i64> {
    clock.parse(&format!(
        "{} {:02}:{:02}",
        day.day(),
        minute / 60,
        minute % 60
    ))
}

/// The person's words for one time, as Unix seconds. `None` when nothing in
/// them reads as a time. Empty words mean 9 tomorrow morning.
pub(crate) fn parse(text: &str, clock: &Clock, now: i64) -> Option<i64> {
    let raw = text.trim();
    if let Some(exact) = clock.parse(raw) {
        return Some(exact);
    }
    let today = dates::parse_day(&clock.day(now))?;
    let hour_now = (now + i64::from(clock.offset_minutes) * 60).rem_euclid(86_400) / 60;
    // Before 4 in the morning, "tomorrow" is the morning ahead.
    let tomorrow = if hour_now < 4 * 60 {
        today
    } else {
        day_plus(today, 1)
    };
    let text = normalize(raw);
    if text.is_empty() {
        return at(clock, tomorrow, 9 * 60);
    }
    // The repeat part ("every 5 minutes until done") isn't part of the time.
    let cut = [
        "every ", "until ", "till ", "repeat", "hourly", "daily", "weekly",
    ]
    .iter()
    .filter_map(|w| text.find(w))
    .min()
    .unwrap_or(text.len());
    let text = text[..cut].trim();
    let words: Vec<&str> = text
        .split(' ')
        .filter(|w| !w.is_empty() && !FILLER.contains(w))
        .collect();
    if let Some(secs) = after(&words) {
        return Some(now + secs);
    }
    if words.is_empty() || words == ["now"] {
        // "every 5 minutes" with no start: the first one in a moment.
        return if cut < normalize(raw).len() || words == ["now"] {
            Some(now + 60)
        } else {
            at(clock, tomorrow, 9 * 60)
        };
    }

    // The day.
    let mut day: Option<Ymd> = None;
    let mut explicit_today = false;
    let mut tonight = false;
    let mut next_week = false;
    for (i, w) in words.iter().enumerate() {
        match *w {
            "today" => {
                day = Some(today);
                explicit_today = true;
            }
            "tonight" => {
                day = Some(today);
                tonight = true;
            }
            "tomorrow" => {
                day = Some(if words.get(i.wrapping_sub(1)) == Some(&"after") {
                    day_plus(tomorrow, 1)
                } else {
                    tomorrow
                });
            }
            "next" => next_week = true,
            w => {
                if let Some(wd) = weekday_of(w) {
                    let mut ahead = (wd - weekday(today)).rem_euclid(7);
                    if next_week && ahead == 0 {
                        ahead = 7;
                    }
                    day = Some(day_plus(today, ahead));
                }
            }
        }
    }
    if day.is_none()
        && let Some((_, found)) = dates::dates_in(text, today).first()
    {
        day = Some(*found);
    }

    // The time of day.
    let mut said: Option<Said> = None;
    let mut skip = false;
    for (i, w) in words.iter().enumerate() {
        if skip {
            skip = false;
            continue;
        }
        // A day of the month ("20 dec") is not an hour.
        let month_next = words.get(i + 1).is_some_and(|n| month_word(n));
        let month_before = i > 0 && month_word(words[i - 1]);
        if month_next
            || (month_before
                && !w.contains([':', '.'])
                && !w.ends_with("am")
                && !w.ends_with("pm")
                && words.get(i + 1).is_none_or(|n| *n != "am" && *n != "pm"))
        {
            continue;
        }
        if let Some((s, used)) = time_word(w, words.get(i + 1).copied()) {
            said = Some(s);
            skip = used;
        }
    }
    if said.is_none() {
        for w in &words {
            if let Some(minute) = part_of_day(w) {
                said = Some(Said {
                    minute,
                    settled: true,
                });
            }
        }
    }

    match (day, said) {
        (Some(day), Some(s)) => {
            let first = at(clock, day, s.minute)?;
            if s.settled {
                // "tonight 12 am" and "midnight" on today mean the one coming.
                if s.minute == 0 && (day == today) && first <= now {
                    return at(clock, day_plus(today, 1), 0);
                }
                return Some(first);
            }
            // "tomorrow 9" is the morning; "tonight 9" or a passed hour today, the evening.
            if tonight || (day == today && first <= now) {
                let later = at(clock, day, s.minute + 12 * 60)?;
                if later > now || explicit_today || tonight {
                    return Some(later);
                }
            }
            Some(first)
        }
        (Some(day), None) => {
            let morning = at(clock, day, 9 * 60)?;
            if day == today && morning <= now && !explicit_today {
                return Some(now + 3600);
            }
            Some(morning)
        }
        (None, Some(s)) => {
            // The next time ahead with these words.
            let mut options = vec![
                at(clock, today, s.minute)?,
                at(clock, day_plus(today, 1), s.minute)?,
            ];
            if !s.settled {
                // "9" is 9 or 21; "12" is noon or midnight.
                let other = (s.minute + 12 * 60) % (24 * 60);
                options.push(at(clock, today, other)?);
                options.push(at(clock, day_plus(today, 1), other)?);
            }
            options.into_iter().filter(|t| *t > now).min()
        }
        (None, None) => None,
    }
}

fn month_word(word: &str) -> bool {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    word.len() >= 3
        && MONTHS.iter().any(|m| word.starts_with(m))
        && word.chars().all(char::is_alphabetic)
}

/// "every 5 minutes", "every hour", "hourly", "every 2 days", "daily",
/// "weekly", or a plain number of minutes, as minutes.
pub(crate) fn every(text: &str) -> Option<u32> {
    let text = normalize(text);
    let words: Vec<&str> = text.split(' ').collect();
    match words.as_slice() {
        ["hourly", ..] => return Some(60),
        ["daily", ..] => return Some(1440),
        ["weekly", ..] => return Some(7 * 1440),
        [n] if n.parse::<u32>().is_ok() => return n.parse().ok(),
        _ => {}
    }
    // "1 hour", "60 minutes", "1h", "30m": a gap given on its own.
    if !words.iter().any(|w| *w == "every" || *w == "each") {
        return match words.as_slice() {
            [n, unit] if n.parse::<f64>().is_ok() => gap(n.parse().ok()?, unit),
            [one] => split_gap(one).or_else(|| gap(1.0, one)),
            _ => None,
        };
    }
    let i = words.iter().position(|w| *w == "every" || *w == "each")?;
    let rest = &words[i + 1..];
    if let Some(m) = rest.first().and_then(|w| split_gap(w)) {
        return Some(m);
    }
    let (n, unit) = match rest {
        [n, unit, ..] if n.parse::<f64>().is_ok() => (n.parse::<f64>().ok()?, *unit),
        ["half", "an", "hours", ..] | ["half", "hours", ..] => (0.5, "hours"),
        ["other", unit, ..] => (2.0, *unit),
        [unit, ..] => (1.0, *unit),
        [] => return None,
    };
    let minutes = match unit.trim_end_matches('s') {
        "minute" => n,
        "hour" => n * 60.0,
        "day" => n * 1440.0,
        "week" => n * 7.0 * 1440.0,
        "morning" | "evening" | "night" | "afternoon" => 1440.0,
        w if weekday_of(w).is_some() => 7.0 * 1440.0,
        _ => return None,
    };
    (minutes >= 1.0).then(|| minutes.round() as u32)
}

/// A gap of `n` of a unit of time, as minutes: only plain units count.
fn gap(n: f64, unit: &str) -> Option<u32> {
    let minutes = match unit.trim_end_matches('s') {
        "minute" | "min" | "m" | "mn" => n,
        "hour" | "hr" | "h" => n * 60.0,
        "day" | "d" => n * 1440.0,
        "week" | "wk" | "w" => n * 7.0 * 1440.0,
        _ => return None,
    };
    (minutes >= 1.0).then(|| minutes.round() as u32)
}

/// "1h", "90min", "2hrs" written as one word.
fn split_gap(word: &str) -> Option<u32> {
    let at = word.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (n, unit) = word.split_at(at);
    if n.is_empty() || unit.is_empty() {
        return None;
    }
    gap(n.parse().ok()?, unit)
}

/// Whether the person's words give a repeat an end or a number of goes:
/// "until 10", "till I'm done", "from 9 to 5", "for 3 days", "5 times".
/// With none, nothing may make one up.
pub(crate) fn names_end(text: &str) -> bool {
    let text = normalize(text);
    let words: Vec<&str> = text.split(' ').collect();
    let timeish = |w: &str| {
        w.starts_with(|c: char| c.is_ascii_digit())
            || matches!(
                w,
                "noon" | "midnight" | "night" | "evening" | "morning" | "bedtime"
            )
    };
    words.iter().enumerate().any(|(i, w)| {
        let next = words.get(i + 1).copied().unwrap_or("");
        let after = &words[(i + 1).min(words.len())..];
        match *w {
            "until" | "till" | "til" | "untill" | "upto" | "between" | "through" | "varaku"
            | "tak" | "stop" | "stops" => true,
            "up" => next == "to",
            "to" => timeish(next),
            // "for" only with a length: "for 3 days", "for a week".
            "for" => {
                after.iter().take(1).any(|n| {
                    n.parse::<f64>().is_ok() || matches!(*n, "a" | "an" | "one" | "two" | "three")
                }) && after
                    .iter()
                    .take(3)
                    .any(|u| gap(1.0, u).is_some() || u.starts_with("month"))
            }
            _ => false,
        }
    }) || count(&text).is_some()
}

/// When a repeat ends: "until done", "until I say stop", "until 2 am".
pub(crate) fn until(text: &str, clock: &Clock, now: i64, start: i64) -> Until {
    let text = normalize(text);
    let Some(i) = text.find("until ").or_else(|| text.find("till ")) else {
        return Until::Never;
    };
    let rest = text[i..].split_once(' ').map_or("", |(_, r)| r).trim();
    if rest.is_empty() || says_done(rest) {
        return Until::Done;
    }
    match parse(rest, clock, now) {
        Some(t) if t > start => Until::At(t),
        Some(t) => Until::At(t + 86_400),
        None => Until::Done,
    }
}

/// Whether an end in words is the person saying they're done.
pub(crate) fn says_done(text: &str) -> bool {
    const DONE: [&str; 9] = [
        "done", "i say", "i'm done", "im done", "stop", "i tell", "finished", "i do it", "i've",
    ];
    let text = normalize(text);
    let text = text
        .trim_start_matches("until ")
        .trim_start_matches("till ")
        .trim();
    text.is_empty() || DONE.iter().any(|w| text.starts_with(w))
}

/// A run count in words: "5 times", "3 runs", "x4", "for 10 days" with a
/// daily repeat is left to the end date instead.
pub(crate) fn count(text: &str) -> Option<u32> {
    let text = normalize(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let n = w
            .trim_start_matches('x')
            .parse::<u32>()
            .ok()
            .or_else(|| number_word(w));
        let next = words.get(i + 1).copied().unwrap_or("");
        if let Some(n) = n
            && (next.starts_with("time") || next.starts_with("run") || w.starts_with('x'))
            && n > 0
        {
            return Some(n);
        }
        if matches!(*w, "once") {
            return Some(1);
        }
        if matches!(*w, "twice") {
            return Some(2);
        }
    }
    None
}

fn number_word(w: &str) -> Option<u32> {
    const WORDS: [&str; 12] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven",
    ];
    WORDS.iter().position(|x| *x == w).map(|i| i as u32)
}

/// When something ends, from words like "31 Dec", "friday" or "2 AM": a
/// day with no time ends at that day's close. `None` when the words are
/// no time at all, like "he replies".
pub(crate) fn end_of(text: &str, clock: &Clock, now: i64, start: i64) -> Option<i64> {
    let words = normalize(text);
    let words = words
        .trim_start_matches("until ")
        .trim_start_matches("till ")
        .trim_start_matches("by ")
        .trim();
    if words.is_empty() {
        return None;
    }
    let t = parse(words, clock, now)?;
    let has_time = words.contains(':')
        || words.contains("am")
        || words.contains("pm")
        || words.contains("noon")
        || words.contains("midnight")
        || words.contains("tonight")
        || words.starts_with("in ");
    let t = if has_time {
        t
    } else {
        clock.day_start(&clock.day(t)).map_or(t, |d| d + 86_399)
    };
    Some(if t > start { t } else { t + 86_400 })
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_gap_in_any_usual_form_is_a_repeat() {
        for (text, minutes) in [
            ("1 hour", 60),
            ("60 minutes", 60),
            ("1h", 60),
            ("every 1h", 60),
            ("every 90min", 90),
            ("hour", 60),
            ("every hour", 60),
            ("hourly", 60),
            ("2 hrs", 120),
        ] {
            assert_eq!(every(text), Some(minutes), "{text}");
        }
        for text in ["2pm", "tomorrow", "in 2 hours", "friday 7pm"] {
            assert_eq!(every(text), None, "{text}");
        }
    }

    #[test]
    fn an_end_counts_only_when_the_person_gave_one() {
        assert!(!names_end("remind me to drink water every hour"));
        assert!(!names_end("Remind me to stretch every 2 hours"));
        assert!(names_end("every hour until 10 pm"));
        assert!(names_end("every 2 hours from 9 to 9pm"));
        assert!(names_end("every day for 3 days"));
        assert!(names_end("every 10 minutes, 5 times"));
        assert!(!names_end("remind me every day to call for my mom"));
    }

    use super::*;

    fn ist() -> Clock {
        Clock {
            zone: "Asia/Kolkata".into(),
            offset_minutes: 330,
            shift_secs: 0,
        }
    }

    fn at_local(text: &str) -> i64 {
        ist().parse(text).expect("time")
    }

    fn reads(words: &str, now: &str) -> String {
        let clock = ist();
        let t = parse(words, &clock, at_local(now)).unwrap_or_else(|| panic!("{words:?} unread"));
        format!("{} {}", clock.day(t), clock.hm(t))
    }

    #[test]
    fn twelve_am_is_midnight_and_said_late_it_is_the_coming_one() {
        assert_eq!(reads("from 12 AM", "2026-12-16 22:41"), "2026-12-17 00:00");
        assert_eq!(reads("12am", "2026-12-16 22:41"), "2026-12-17 00:00");
        assert_eq!(reads("midnight", "2026-12-16 22:41"), "2026-12-17 00:00");
        assert_eq!(
            reads("tonight 12 am", "2026-12-16 22:41"),
            "2026-12-17 00:00"
        );
        assert_eq!(reads("12 pm", "2026-12-16 08:00"), "2026-12-16 12:00");
        assert_eq!(reads("noon", "2026-12-16 13:00"), "2026-12-17 12:00");
        // A bare 12 late in the evening is the midnight coming.
        assert_eq!(reads("12", "2026-12-16 22:41"), "2026-12-17 00:00");
    }

    #[test]
    fn hours_without_am_or_pm_take_the_next_one_ahead() {
        assert_eq!(reads("9", "2026-12-16 22:00"), "2026-12-17 09:00");
        assert_eq!(reads("6", "2026-12-16 14:00"), "2026-12-16 18:00");
        assert_eq!(reads("6:30", "2026-12-16 05:00"), "2026-12-16 06:30");
        assert_eq!(reads("6pm", "2026-12-16 19:00"), "2026-12-17 18:00");
        assert_eq!(reads("21:15", "2026-12-16 10:00"), "2026-12-16 21:15");
    }

    #[test]
    fn days_in_words() {
        assert_eq!(reads("tmrw 9", "2026-12-16 22:00"), "2026-12-17 09:00");
        assert_eq!(
            reads("tomorrow 9am", "2026-12-16 10:00"),
            "2026-12-17 09:00"
        );
        assert_eq!(reads("tomorrow", "2026-12-16 10:00"), "2026-12-17 09:00");
        assert_eq!(
            reads("day after tomorrow 7 pm", "2026-12-16 10:00"),
            "2026-12-18 19:00"
        );
        assert_eq!(reads("today 5pm", "2026-12-16 10:00"), "2026-12-16 17:00");
        assert_eq!(reads("tonight", "2026-12-16 10:00"), "2026-12-16 21:00");
        assert_eq!(reads("tonight 9", "2026-12-16 10:00"), "2026-12-16 21:00");
        // 2026-12-16 is a Wednesday.
        assert_eq!(reads("friday 7pm", "2026-12-16 10:00"), "2026-12-18 19:00");
        assert_eq!(
            reads("next wednesday", "2026-12-16 10:00"),
            "2026-12-23 09:00"
        );
        assert_eq!(reads("20 dec 9:30", "2026-12-16 10:00"), "2026-12-20 09:30");
        assert_eq!(
            reads("Dec 20 at 6 pm", "2026-12-16 10:00"),
            "2026-12-20 18:00"
        );
        assert_eq!(
            reads("2026-12-20 09:30", "2026-12-16 10:00"),
            "2026-12-20 09:30"
        );
        // After midnight, tomorrow is the morning ahead.
        assert_eq!(reads("tomorrow 8", "2026-12-17 01:30"), "2026-12-17 08:00");
    }

    #[test]
    fn in_so_long() {
        assert_eq!(reads("in 20 min", "2026-12-16 10:00"), "2026-12-16 10:20");
        assert_eq!(reads("in 2 hours", "2026-12-16 10:00"), "2026-12-16 12:00");
        assert_eq!(reads("in an hour", "2026-12-16 10:00"), "2026-12-16 11:00");
        assert_eq!(
            reads("in half an hour", "2026-12-16 10:00"),
            "2026-12-16 10:30"
        );
    }

    #[test]
    fn no_time_is_nine_tomorrow_and_nonsense_is_none() {
        assert_eq!(reads("", "2026-12-16 10:00"), "2026-12-17 09:00");
        let clock = ist();
        assert_eq!(
            parse("whenever", &clock, at_local("2026-12-16 10:00")),
            None
        );
    }

    #[test]
    fn counts_and_end_days() {
        assert_eq!(count("5 times"), Some(5));
        assert_eq!(count("for three runs"), Some(3));
        assert_eq!(count("x4"), Some(4));
        assert_eq!(count("twice"), Some(2));
        assert_eq!(count("every 5 minutes"), None);
        let clock = ist();
        let now = at_local("2026-12-16 10:00");
        assert_eq!(
            end_of("until 31 Dec", &clock, now, now).map(|t| clock.local(t)),
            Some(clock.local(at_local("2026-12-31 23:59") + 59))
        );
        assert_eq!(
            end_of("2 AM", &clock, now, now),
            Some(at_local("2026-12-17 02:00"))
        );
        assert_eq!(end_of("he replies", &clock, now, now), None);
    }

    #[test]
    fn repeats_and_their_end() {
        assert_eq!(every("every 5 minutes"), Some(5));
        assert_eq!(every("every 5 mins"), Some(5));
        assert_eq!(every("every hour"), Some(60));
        assert_eq!(every("hourly"), Some(60));
        assert_eq!(every("every 2 hours"), Some(120));
        assert_eq!(every("daily"), Some(1440));
        assert_eq!(every("every morning"), Some(1440));
        assert_eq!(every("every monday"), Some(7 * 1440));
        assert_eq!(every("15"), Some(15));
        assert_eq!(every("tomorrow"), None);
        let clock = ist();
        let now = at_local("2026-12-16 22:41");
        let start = at_local("2026-12-17 00:00");
        assert_eq!(until("until done", &clock, now, start), Until::Done);
        assert_eq!(until("till I say stop", &clock, now, start), Until::Done);
        assert_eq!(until("every 5 min", &clock, now, start), Until::Never);
        assert_eq!(
            until("until 2 am", &clock, now, start),
            Until::At(at_local("2026-12-17 02:00"))
        );
        // The start inside a whole sentence.
        assert_eq!(
            reads("from 12 AM every 5 minutes until done", "2026-12-16 22:41"),
            "2026-12-17 00:00"
        );
    }
}
