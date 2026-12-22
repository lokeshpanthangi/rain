//! Mira changes RAIN's own settings when the person asks in chat: her
//! name, quiet hours, the morning brief, a space's colour and name, and the
//! app's own settings (look, text size, reading aloud...). Only on the
//! person's own turn, never from a wake, a scheduled run or a job, and
//! never keys, passwords or connections' secrets.

use serde_json::{Value, json};

use crate::{RainCore, RainError, SPACE_COLORS, Tool, ToolHost, ToolResult, Toolkit, assist};

pub(crate) const SETTINGS: &str = "settings";

/// A setting the app itself keeps (look, text size...), as the app tells it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppSetting {
    /// The name Mira uses to change it, like "look".
    pub key: String,
    /// What the person sees in Settings, like "Look".
    pub label: String,
    /// What it is now, like "dark".
    pub value: String,
    /// The values it takes, when there are only a few.
    pub choices: Vec<String>,
}

pub(crate) fn tool() -> Tool {
    assist::tool(
        SETTINGS,
        "RAIN's own settings. You can change every one of them when they ask: never tell them to \
         go to Settings themselves.\n\
         - show: every setting with its value now.\n\
         - change: `key` and `value`. Times as HH:MM or plain words like \"6 am\"; \"off\" turns \
         a thing off. quiet_hours takes \"22:30 to 08:00\" or \"off\".\n\
         Keys: name (yours), quiet_hours, unasked_messages, morning_brief, brief_time, \
         event_heads_up (minutes before), lunch_check, dinner_check, look_at_day (minutes), \
         messages_per_day, space_colour, space_name, and the app's own: look, text_size, \
         read_aloud, reply_suggestions, online_speech, update_by_itself. Change only what they \
         asked, then say in a line what it is now.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["show", "change"] },
                "key": { "type": "string" },
                "value": { "type": "string" }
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

/// "06:00", "6", "6 am", "6:30pm", "18.30" → minutes after midnight.
pub(crate) fn clock_minutes(text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase().replace('.', ":");
    let (body, pm, am) = if let Some(b) = t.strip_suffix("pm").or_else(|| t.strip_suffix("p")) {
        (b.trim().to_owned(), true, false)
    } else if let Some(b) = t.strip_suffix("am").or_else(|| t.strip_suffix("a")) {
        (b.trim().to_owned(), false, true)
    } else {
        (t.clone(), false, false)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h.trim().parse::<i64>().ok()?, m.trim().parse::<i64>().ok()?),
        None => (body.trim().parse::<i64>().ok()?, 0),
    };
    if !(0..60).contains(&m) {
        return None;
    }
    let h = match (am, pm) {
        (true, _) if h == 12 => 0,
        (_, true) if h < 12 => h + 12,
        (true, _) | (_, true) if !(1..=12).contains(&h) => return None,
        _ => h,
    };
    (0..24).contains(&h).then_some(h * 60 + m)
}

fn hhmm(m: i64) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn is_off(v: &str) -> bool {
    matches!(
        v.trim().to_lowercase().as_str(),
        "off" | "no" | "none" | "never" | "false" | "0" | "disable" | "disabled" | "band" | "stop"
    )
}

fn is_on(v: &str) -> bool {
    matches!(
        v.trim().to_lowercase().as_str(),
        "on" | "yes" | "true" | "1" | "enable" | "enabled" | "start" | "chalu"
    )
}

fn on_off(v: &str) -> Result<bool, String> {
    if is_on(v) {
        Ok(true)
    } else if is_off(v) {
        Ok(false)
    } else {
        Err(format!("\"{v}\": give on or off."))
    }
}

fn number(v: &str) -> Option<u32> {
    v.split_whitespace().next()?.trim().parse().ok()
}

/// The key as the model wrote it, made one of ours.
fn key_of(raw: &str) -> String {
    let k = raw.trim().to_lowercase().replace([' ', '-'], "_");
    match k.as_str() {
        "assistant_name" | "your_name" | "name" | "assistant" => "name",
        "quiet" | "quiet_time" | "quiet_hours" | "do_not_disturb" | "dnd" => "quiet_hours",
        "nudges" | "unasked" | "unasked_messages" | "check_ins" | "proactive" => "unasked_messages",
        "brief" | "morning_brief" | "day_brief" => "morning_brief",
        "brief_time" | "brief_at" => "brief_time",
        "heads_up" | "event_heads_up" | "lead" | "lead_minutes" | "before_events" => {
            "event_heads_up"
        }
        "lunch" | "lunch_check" | "lunch_at" => "lunch_check",
        "dinner" | "dinner_check" | "dinner_at" => "dinner_check",
        "heartbeat" | "look_at_day" | "heartbeat_minutes" => "look_at_day",
        "max_per_day" | "messages_per_day" => "messages_per_day",
        "colour" | "color" | "space_colour" | "space_color" | "chat_colour" | "chat_color" => {
            "space_colour"
        }
        "space_name" | "chat_name" | "title" | "rename" => "space_name",
        "theme" | "dark_mode" | "look" | "mode" => "look",
        "size" | "text_size" | "font_size" => "text_size",
        "read_aloud" | "voice" | "speak" => "read_aloud",
        "suggestions" | "reply_suggestions" | "chips" => "reply_suggestions",
        "online_speech" | "speech_online" => "online_speech",
        "auto_update" | "update_by_itself" | "updates" => "update_by_itself",
        other => return other.to_owned(),
    }
    .to_owned()
}

impl RainCore {
    /// Every setting Mira can change, with its value now, one per line.
    fn settings_list(
        &self,
        kit: &Toolkit,
        host: Option<&dyn ToolHost>,
    ) -> Result<String, RainError> {
        let s = self.nudge_settings()?;
        let quiet = if s.quiet_from == s.quiet_to {
            "off".to_owned()
        } else {
            format!("{} to {}", s.quiet_from, s.quiet_to)
        };
        let blank = |v: &str| {
            if v.is_empty() {
                "off".to_owned()
            } else {
                v.to_owned()
            }
        };
        let mut lines = vec![
            format!("name: {}", self.assistant_name()?),
            format!("quiet_hours: {quiet}"),
            format!("unasked_messages: {}", if s.enabled { "on" } else { "off" }),
            format!(
                "morning_brief: {}",
                if s.brief_enabled { "on" } else { "off" }
            ),
            format!("brief_time: {}", s.brief_at),
            format!("event_heads_up: {} minutes before", s.lead_minutes),
            format!("lunch_check: {}", blank(&s.lunch_at)),
            format!("dinner_check: {}", blank(&s.dinner_at)),
            format!("look_at_day: every {} minutes", s.heartbeat_minutes),
            if s.max_per_day == 0 {
                "messages_per_day: no limit".to_owned()
            } else {
                format!("messages_per_day: {}", s.max_per_day)
            },
        ];
        if let Some(chat) = &kit.chat {
            let row: Option<(String, Option<String>)> = self
                .db()
                .query_row(
                    "SELECT title, color FROM conversation WHERE id = ?1",
                    rusqlite::params![chat],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            if let Some((title, color)) = row {
                lines.push(format!("space_name: {title}"));
                lines.push(format!(
                    "space_colour: {} (takes plain, {})",
                    color.unwrap_or_else(|| "plain".into()),
                    SPACE_COLORS.join(", ")
                ));
            }
        }
        if let Some(h) = host {
            for a in h.app_settings() {
                let choices = if a.choices.is_empty() {
                    String::new()
                } else {
                    format!(" (takes {})", a.choices.join(", "))
                };
                lines.push(format!("{}: {}{choices}", a.key, a.value));
            }
        }
        Ok(lines.join("\n"))
    }

    pub(crate) fn settings_call(
        &self,
        id: &str,
        input: &Value,
        kit: &Toolkit,
        host: Option<&dyn ToolHost>,
    ) -> ToolResult {
        let get = |k: &str| {
            input
                .get(k)
                .and_then(|v| match v {
                    Value::String(s) => Some(s.trim().to_owned()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(if *b { "on".into() } else { "off".into() }),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
        };
        let key = get("key")
            .or_else(|| get("setting"))
            .or_else(|| get("name"));
        let value = get("value").or_else(|| get("to"));
        let act = get("action").unwrap_or_else(|| {
            if key.is_some() {
                "change".into()
            } else {
                "show".into()
            }
        });
        if matches!(act.as_str(), "show" | "list" | "get" | "read") {
            return match self.settings_list(kit, host) {
                Ok(list) => result(id, list, false),
                Err(e) => result(id, e.to_string(), true),
            };
        }
        // A change only on the person's own turn: a wake, a scheduled run or
        // a job never changes how RAIN works.
        if kit.asked.trim().is_empty() {
            return result(
                id,
                "Settings change only when the person asks in chat. Tell them what you'd change."
                    .into(),
                true,
            );
        }
        let (Some(key), Some(value)) = (key, value) else {
            return result(
                id,
                "change needs `key` and `value`. Use show to see the keys.".into(),
                true,
            );
        };
        match self.change_setting(&key_of(&key), &value, kit, host) {
            Ok(now) => result(id, format!("Done. {now}"), false),
            Err(why) => result(id, why, true),
        }
    }

    fn change_setting(
        &self,
        key: &str,
        value: &str,
        kit: &Toolkit,
        host: Option<&dyn ToolHost>,
    ) -> Result<String, String> {
        let plain = |e: RainError| e.to_string();
        let mut s = self.nudge_settings().map_err(plain)?;
        let time = |v: &str| {
            clock_minutes(v)
                .map(hhmm)
                .ok_or_else(|| format!("\"{v}\" isn't a time. Give it like 06:00 or 6 am."))
        };
        let line = match key {
            "name" => {
                let name = self.set_assistant_name(value.to_owned()).map_err(plain)?;
                return Ok(format!("Your name is {name} now."));
            }
            "quiet_hours" => {
                if is_off(value) {
                    s.quiet_from = "00:00".into();
                    s.quiet_to = "00:00".into();
                    "Quiet hours are off.".to_owned()
                } else {
                    let v = value.to_lowercase();
                    let (a, b) = v
                        .split_once(" to ")
                        .or_else(|| v.split_once(" till "))
                        .or_else(|| v.split_once(" until "))
                        .or_else(|| v.split_once('-'))
                        .or_else(|| v.split_once('–'))
                        .ok_or("quiet_hours takes \"22:30 to 08:00\" or \"off\".")?;
                    s.quiet_from = time(a)?;
                    s.quiet_to = time(b)?;
                    format!("Quiet hours are {} to {}.", s.quiet_from, s.quiet_to)
                }
            }
            "unasked_messages" => {
                s.enabled = on_off(value)?;
                format!(
                    "Messages on your own are {}.",
                    if s.enabled { "on" } else { "off" }
                )
            }
            "morning_brief" => {
                if let Some(m) = clock_minutes(value) {
                    s.brief_enabled = true;
                    s.brief_at = hhmm(m);
                } else {
                    s.brief_enabled = on_off(value)?;
                }
                if s.brief_enabled {
                    format!("The morning brief is on, at {}.", s.brief_at)
                } else {
                    "The morning brief is off.".into()
                }
            }
            "brief_time" => {
                s.brief_at = time(value)?;
                s.brief_enabled = true;
                format!("The morning brief comes at {}.", s.brief_at)
            }
            "event_heads_up" => {
                s.lead_minutes = if is_off(value) {
                    0
                } else {
                    number(value).ok_or("Give the minutes, like 10.")?
                };
                if s.lead_minutes == 0 {
                    "No heads-up before events.".into()
                } else {
                    format!("A heads-up {} minutes before events.", s.lead_minutes)
                }
            }
            "lunch_check" | "dinner_check" => {
                let v = if is_off(value) {
                    String::new()
                } else {
                    time(value)?
                };
                let meal = if key == "lunch_check" {
                    "lunch"
                } else {
                    "dinner"
                };
                let line = if v.is_empty() {
                    format!("No {meal} check.")
                } else {
                    format!("The {meal} check is at {v}.")
                };
                if key == "lunch_check" {
                    s.lunch_at = v;
                } else {
                    s.dinner_at = v;
                }
                line
            }
            "look_at_day" => {
                s.heartbeat_minutes = if is_off(value) {
                    0
                } else {
                    number(value).ok_or("Give the minutes, like 60.")?
                };
                if s.heartbeat_minutes == 0 {
                    "You no longer look at the day on your own.".into()
                } else {
                    format!("You look at the day every {} minutes.", s.heartbeat_minutes)
                }
            }
            "messages_per_day" => {
                let v = value.trim().to_lowercase();
                s.max_per_day =
                    if ["no limit", "unlimited", "none", "off", "any", "0"].contains(&v.as_str()) {
                        0
                    } else {
                        number(value).ok_or("Give a number, like 4, or \"no limit\".")?
                    };
                if s.max_per_day == 0 {
                    "No limit on messages a day.".into()
                } else {
                    format!("At most {} messages a day.", s.max_per_day)
                }
            }
            "space_colour" => {
                let chat = kit.chat.clone().ok_or("There's no chat here to colour.")?;
                let v = value.trim().to_lowercase();
                let color =
                    (!matches!(v.as_str(), "plain" | "none" | "off" | "default")).then_some(v);
                self.set_conversation_color(chat, color.clone())
                    .map_err(plain)?;
                return Ok(match color {
                    Some(c) => format!("This space is {c} now."),
                    None => "This space is plain now.".into(),
                });
            }
            "space_name" => {
                let chat = kit.chat.clone().ok_or("There's no chat here to name.")?;
                self.rename_conversation(chat, value.to_owned())
                    .map_err(plain)?;
                return Ok(format!("This space is called \"{value}\" now."));
            }
            other => {
                let Some(h) = host else {
                    return Err(format!(
                        "\"{other}\" isn't a setting. Use show to see them."
                    ));
                };
                if !h.app_settings().iter().any(|a| a.key == other) {
                    return Err(format!(
                        "\"{other}\" isn't a setting. Use show to see them."
                    ));
                }
                // Said loosely: the phone's look, bigger text, on and off.
                let v = value.trim().to_lowercase();
                let value = match (other, v.as_str()) {
                    (
                        "look",
                        "system" | "auto" | "automatic" | "device" | "default" | "phone's"
                        | "follow phone" | "follow the phone" | "same as phone",
                    ) => "phone".to_owned(),
                    ("text_size", "big" | "bigger" | "larger" | "huge") => "large".to_owned(),
                    ("text_size", "smaller" | "tiny" | "little") => "small".to_owned(),
                    ("text_size", "normal" | "medium" | "regular") => "default".to_owned(),
                    _ if is_on(&v)
                        && h.app_settings()
                            .iter()
                            .any(|a| a.key == other && a.choices.contains(&"on".to_owned())) =>
                    {
                        "on".to_owned()
                    }
                    _ if is_off(&v)
                        && h.app_settings()
                            .iter()
                            .any(|a| a.key == other && a.choices.contains(&"off".to_owned())) =>
                    {
                        "off".to_owned()
                    }
                    _ => value.to_owned(),
                };
                return match h.set_app_setting(other.to_owned(), value.clone()) {
                    None => Ok(h
                        .app_settings()
                        .into_iter()
                        .find(|a| a.key == other)
                        .map_or_else(
                            || format!("{other} is changed."),
                            |a| format!("{} is {} now.", a.label, a.value),
                        )),
                    Some(why) => Err(why),
                };
            }
        };
        self.set_nudge_settings(s).map_err(plain)?;
        if let Some(h) = host {
            h.reminders_changed();
        }
        Ok(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_words_become_times() {
        assert_eq!(clock_minutes("6 am"), Some(360));
        assert_eq!(clock_minutes("06:00"), Some(360));
        assert_eq!(clock_minutes("6:30pm"), Some(18 * 60 + 30));
        assert_eq!(clock_minutes("12 am"), Some(0));
        assert_eq!(clock_minutes("12 pm"), Some(720));
        assert_eq!(clock_minutes("22.30"), Some(22 * 60 + 30));
        assert_eq!(clock_minutes("25:00"), None);
        assert_eq!(clock_minutes("soon"), None);
    }

    #[test]
    fn keys_in_other_words_land_on_ours() {
        assert_eq!(key_of("Quiet Hours"), "quiet_hours");
        assert_eq!(key_of("dark-mode"), "look");
        assert_eq!(key_of("color"), "space_colour");
    }
}
