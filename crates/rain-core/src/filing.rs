//! Filing from chat: when the person tells the assistant about a bill or a
//! trip in any chat, it goes into the same Bills and Trips lists that the
//! text and mail scans fill. One list either way: a bill the scans already
//! found is matched by payee and day, a trip by its train or flight number
//! and day, so telling it twice, or telling it after a text came, never
//! makes a second entry.
//!
//! These only write the person's own lists on the phone. Nothing is paid,
//! booked or sent.

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::dates::{self, Ymd};
use crate::dues::{self, DueKind, Found};
use crate::trips::{Booking, TripMode};
use crate::{RainCore, ToolHost, assist, now};

pub(crate) const SAVE_BILL: &str = "save_bill";
pub(crate) const BILL_PAID: &str = "mark_bill_paid";
pub(crate) const SAVE_TRIP: &str = "save_trip";

/// Where things told in chat say they came from.
const FROM_CHAT: &str = "Chat";

pub(crate) fn filing_tools() -> Vec<rain_llm::Tool> {
    vec![
        assist::tool(
            SAVE_BILL,
            "Put a bill, subscription renewal, card due, EMI, premium or recharge the person \
             tells you about on their Bills list, with a heads-up before the day. If the list \
             already has that payee near that day, the two are kept as one. Only writes the \
             person's own list on this phone; it never pays.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Who gets paid, like \"Airtel\" or \"HDFC credit card\"" },
                    "day": { "type": "string", "description": "Due or renewal day, YYYY-MM-DD, local" },
                    "amount": { "type": "number", "description": "Rupees, when the person said how much" },
                    "kind": { "type": "string", "enum": ["subscription", "bill", "card", "loan", "insurance", "recharge"] }
                },
                "required": ["name", "day"]
            }),
        ),
        assist::tool(
            BILL_PAID,
            "Mark a bill on the Bills list paid when the person says they paid it, so its \
             heads-up stops. Matches by payee, and by day when given.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "day": { "type": "string", "description": "YYYY-MM-DD, when there may be more than one" }
                },
                "required": ["name"]
            }),
        ),
        assist::tool(
            SAVE_TRIP,
            "Put a train or flight the person tells you about on their Trips list, with a \
             \"leave by\" heads-up. If the list already has the same train or flight on that \
             day (from a booking text or mail), it is updated, not added again. Only writes the \
             person's own list; it never books.",
            json!({
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["train", "flight"] },
                    "number": { "type": "string", "description": "Train number like 12728 or flight like 6E 5321" },
                    "from": { "type": "string" },
                    "to": { "type": "string" },
                    "day": { "type": "string", "description": "Departure day, YYYY-MM-DD, local" },
                    "departs": { "type": "string", "description": "HH:MM, local, when known" },
                    "arrives": { "type": "string", "description": "HH:MM, local, when known" },
                    "pnr": { "type": "string" },
                    "seats": { "type": "string" }
                },
                "required": ["mode", "number", "from", "to", "day"]
            }),
        ),
    ]
}

/// "07:45" as minutes after midnight.
fn minutes(text: Option<&str>) -> Option<u32> {
    let (h, m) = text?.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn kind_of(text: Option<&str>) -> DueKind {
    match text.unwrap_or("") {
        "subscription" => DueKind::Subscription,
        "card" => DueKind::Card,
        "loan" => DueKind::Loan,
        "insurance" => DueKind::Insurance,
        "recharge" => DueKind::Recharge,
        _ => DueKind::Bill,
    }
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn day_of(input: &Value) -> Result<Ymd, String> {
    let raw = text(input, "day").ok_or("Give the day as YYYY-MM-DD.")?;
    dates::parse_day(raw).ok_or_else(|| format!("\"{raw}\" isn't a day like 2026-12-20."))
}

impl RainCore {
    pub(crate) fn save_bill_for_model(
        &self,
        host: &dyn ToolHost,
        input: &Value,
    ) -> Result<String, String> {
        let name = text(input, "name").ok_or("Say who the bill is to.")?;
        let day = day_of(input)?;
        let amount = input["amount"]
            .as_f64()
            .filter(|a| a.is_finite() && *a > 0.0 && *a < 1e9)
            .map(|a| (a * 100.0).round() as i64);
        let found = Found {
            name: name.chars().take(60).collect(),
            kind: kind_of(input["kind"].as_str()),
            amount,
            day,
        };
        let failed = |e: crate::RainError| e.to_string();
        let n = dates::ordinal(day);
        let already = self.dues_list().map_err(failed)?.into_iter().find(|d| {
            dues::same_payee(&d.name, &found.name)
                && dates::parse_day(&d.due_day).is_some_and(|x| (dates::ordinal(x) - n).abs() <= 3)
        });
        {
            let mut db = self.db();
            let tx = db.transaction().map_err(|e| e.to_string())?;
            let source_ref = format!("chat:{}:{}", dues::norm(&found.name), day.day());
            dues::keep(&tx, &source_ref, &found, FROM_CHAT, None, now()).map_err(failed)?;
            tx.commit().map_err(|e| e.to_string())?;
        }
        let items = self.dues_list().map_err(failed)?;
        if self.sync_due_reminders(&items).map_err(failed)? {
            host.reminders_changed();
        }
        Ok(match already {
            Some(d) => format!(
                "{} on {} was already on the Bills list (seen in {}). Kept as one entry{}.",
                d.name,
                d.due_day,
                d.sources.join(", "),
                if amount.is_some() && d.amount != amount {
                    ", with the amount you gave"
                } else {
                    ""
                }
            ),
            None => format!(
                "Added {} on {} to the Bills list, with a heads-up before the day.",
                found.name,
                day.day()
            ),
        })
    }

    pub(crate) fn bill_paid_for_model(
        &self,
        host: &dyn ToolHost,
        input: &Value,
    ) -> Result<String, String> {
        let name = text(input, "name").ok_or("Say which bill.")?;
        let day = text(input, "day").and_then(dates::parse_day);
        let items = self.dues_list().map_err(|e| e.to_string())?;
        let matches: Vec<_> = items
            .iter()
            .filter(|d| !d.paid && dues::same_payee(&d.name, name))
            .filter(|d| day.is_none_or(|x| d.due_day == x.day()))
            .collect();
        let d = match matches.as_slice() {
            [] => return Err(format!("There's no unpaid bill for {name} on the list.")),
            [one] => *one,
            many => {
                return Err(format!(
                    "More than one bill matches: {}. Give the day.",
                    many.iter()
                        .map(|d| format!("{} on {}", d.name, d.due_day))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        };
        self.db()
            .execute(
                "INSERT OR IGNORE INTO due_paid (key, at) VALUES (?1, ?2)",
                params![d.key, now()],
            )
            .map_err(|e| e.to_string())?;
        let items = self.dues_list().map_err(|e| e.to_string())?;
        if self.sync_due_reminders(&items).map_err(|e| e.to_string())? {
            host.reminders_changed();
        }
        Ok(format!("Marked {} on {} paid.", d.name, d.due_day))
    }

    pub(crate) fn save_trip_for_model(
        &self,
        host: &dyn ToolHost,
        input: &Value,
    ) -> Result<String, String> {
        let mode = match text(input, "mode") {
            Some("flight") => TripMode::Flight,
            Some("train") => TripMode::Train,
            _ => return Err("Say whether it's a train or a flight.".into()),
        };
        let number = text(input, "number").ok_or("Give the train or flight number.")?;
        let from = text(input, "from").ok_or("Say where it leaves from.")?;
        let to = text(input, "to").ok_or("Say where it goes.")?;
        let day = day_of(input)?;
        let mut pnr = text(input, "pnr").unwrap_or("").to_owned();
        let squeezed = number.replace(' ', "").to_lowercase();
        // The same train or flight on the same day, found in a text or mail or told before.
        let existing: Option<String> = self
            .db()
            .query_row(
                "SELECT pnr FROM trip WHERE day = ?1
                   AND lower(replace(number, ' ', '')) = ?2
                   AND (?3 = '' OR pnr = '' OR pnr = ?3)
                 ORDER BY found_at LIMIT 1",
                params![day.day(), squeezed, pnr],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let known = existing.is_some();
        if let Some(old) = existing
            && pnr.is_empty()
        {
            pnr = old;
        }
        let b = Booking {
            mode,
            pnr,
            number: number.chars().take(12).collect(),
            from: from.chars().take(40).collect(),
            to: to.chars().take(40).collect(),
            day,
            departs: minutes(text(input, "departs")),
            arrives: minutes(text(input, "arrives")),
            seats: text(input, "seats")
                .unwrap_or("")
                .chars()
                .take(40)
                .collect(),
            class: String::new(),
        };
        self.keep_booking("chat", &b, "", FROM_CHAT, None)
            .map_err(|e| e.to_string())?;
        let trips = self.trips_list().map_err(|e| e.to_string())?;
        if self
            .sync_trip_reminders(&trips)
            .map_err(|e| e.to_string())?
        {
            host.reminders_changed();
        }
        Ok(if known {
            format!(
                "{number} on {} was already on the Trips list; updated it.",
                day.day()
            )
        } else {
            format!(
                "Added {number}, {from} to {to} on {}, to the Trips list{}.",
                day.day(),
                if b.departs.is_some() {
                    ", with a \"leave by\" heads-up"
                } else {
                    ""
                }
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read() {
        assert_eq!(minutes(Some("07:45")), Some(465));
        assert_eq!(minutes(Some("24:00")), None);
        assert_eq!(minutes(None), None);
    }
}
