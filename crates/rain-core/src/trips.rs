//! Trip autopilot: a train or flight booked in a text or mail becomes a
//! trip with its times, seats and PNR, a "leave by" heads-up and the ticket
//! ready to show.
//!
//! What can be live and what can't, said plainly to the person:
//! - Flights: live status when the person adds their own AeroDataBox key
//!   (from RapidAPI); otherwise times as booked, with a link to check.
//! - Trains: Indian Railways has no open status service an app can call
//!   without a server, so times are as booked and the official NTES page is
//!   one tap away.

use rusqlite::params;
use serde_json::Value;

use crate::dates::{self, Ymd};
use crate::texts::{has_one_time_code, safe_texts};
use crate::{RainCore, RainError, ToolHost, apps, now};

/// The secret the flight data key is kept under.
pub(crate) const FLIGHT_KEY: &str = "flight_data_key";

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TripMode {
    Train,
    Flight,
}

/// One journey.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Trip {
    /// Steady: the PNR and the train or flight.
    pub key: String,
    pub mode: TripMode,
    /// "Train 12728, Secunderabad to Visakhapatnam".
    pub title: String,
    pub pnr: String,
    /// "12728" or "6E 5321".
    pub number: String,
    pub from: String,
    pub to: String,
    /// Unix seconds, as booked or, for flights with a key, as now expected.
    pub departs_at: Option<i64>,
    pub arrives_at: Option<i64>,
    /// "S3 45, S3 46" or "12A".
    pub seats: String,
    /// "SL", "3A", "Economy".
    pub class: String,
    /// When to leave for the station or airport.
    pub leave_by: Option<i64>,
    /// "On time", "Delayed 25 min, now 08:40", "As booked; live status needs a key".
    pub status: String,
    /// True when `status` came from a live source just now.
    pub live: bool,
    /// Terminal and gate when known.
    pub gate: String,
    /// Where to check by hand: NTES for trains, a search for flights.
    pub check_link: String,
    /// The booking text itself, without anything that looks like a code.
    pub ticket: String,
    /// "Texts", "Gmail" or "Outlook".
    pub source: String,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TripsOverview {
    pub trips: Vec<Trip>,
    pub note: String,
    /// Minutes the person needs to reach the station or airport.
    pub travel_minutes: u32,
    /// Whether a flight data key is saved.
    pub has_flight_key: bool,
}

const AIRLINES: &[(&str, &str)] = &[
    ("6E", "IndiGo"),
    ("AI", "Air India"),
    ("IX", "Air India Express"),
    ("I5", "Air India Express"),
    ("UK", "Vistara"),
    ("SG", "SpiceJet"),
    ("QP", "Akasa Air"),
    ("G8", "Go First"),
    ("9I", "Alliance Air"),
    ("S5", "Star Air"),
    ("EK", "Emirates"),
    ("QR", "Qatar Airways"),
    ("EY", "Etihad"),
    ("SQ", "Singapore Airlines"),
    ("LH", "Lufthansa"),
    ("BA", "British Airways"),
    ("TG", "Thai Airways"),
    ("FZ", "flydubai"),
    ("WY", "Oman Air"),
    ("UL", "SriLankan"),
];

/// Airports and stations people in India use most, for names.
const PLACES: &[(&str, &str)] = &[
    ("HYD", "Hyderabad"),
    ("BLR", "Bengaluru"),
    ("DEL", "Delhi"),
    ("BOM", "Mumbai"),
    ("MAA", "Chennai"),
    ("CCU", "Kolkata"),
    ("GOI", "Goa"),
    ("GOX", "Goa"),
    ("COK", "Kochi"),
    ("PNQ", "Pune"),
    ("AMD", "Ahmedabad"),
    ("JAI", "Jaipur"),
    ("LKO", "Lucknow"),
    ("VTZ", "Visakhapatnam"),
    ("TRV", "Thiruvananthapuram"),
    ("IXC", "Chandigarh"),
    ("GAU", "Guwahati"),
    ("PAT", "Patna"),
    ("BBI", "Bhubaneswar"),
    ("NAG", "Nagpur"),
    ("IDR", "Indore"),
    ("SXR", "Srinagar"),
    ("VGA", "Vijayawada"),
    ("TIR", "Tirupati"),
    ("RJA", "Rajahmundry"),
    ("DXB", "Dubai"),
    ("SIN", "Singapore"),
    ("LHR", "London"),
    ("BKK", "Bangkok"),
    ("DOH", "Doha"),
    ("SC", "Secunderabad"),
    ("HYB", "Hyderabad Deccan"),
    ("KCG", "Kacheguda"),
    ("LPI", "Lingampalli"),
    ("NDLS", "New Delhi"),
    ("NZM", "Hazrat Nizamuddin"),
    ("CSMT", "Mumbai CSMT"),
    ("LTT", "Lokmanya Tilak"),
    ("MAS", "Chennai Central"),
    ("MS", "Chennai Egmore"),
    ("SBC", "KSR Bengaluru"),
    ("YPR", "Yesvantpur"),
    ("SMVB", "SMVT Bengaluru"),
    ("VSKP", "Visakhapatnam"),
    ("BZA", "Vijayawada"),
    ("HWH", "Howrah"),
    ("PUNE", "Pune"),
    ("TPTY", "Tirupati"),
    ("GNT", "Guntur"),
    ("WL", "Warangal"),
    ("KZJ", "Kazipet"),
    ("RJY", "Rajahmundry"),
    ("BBS", "Bhubaneswar"),
    ("ERS", "Ernakulam"),
];

fn place(code: &str) -> String {
    PLACES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_owned(), |(_, n)| format!("{n} ({code})"))
}

/// A booking read from one text or mail, before times are put in a zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Booking {
    pub mode: TripMode,
    pub pnr: String,
    pub number: String,
    pub from: String,
    pub to: String,
    pub day: Ymd,
    /// Minutes after midnight, local to the departure.
    pub departs: Option<u32>,
    pub arrives: Option<u32>,
    pub seats: String,
    pub class: String,
}

/// Words after a marker like "PNR", "TRN", "DOJ": "PNR:4123456789", "PNR - X".
fn after<'a>(text: &'a str, lower: &str, marker: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(found) = lower[from..].find(marker) {
        let pos = from + found;
        from = pos + marker.len();
        let before_ok = pos == 0 || !lower.as_bytes()[pos - 1].is_ascii_alphanumeric();
        let after_ok = !lower
            .as_bytes()
            .get(from)
            .is_some_and(|b| b.is_ascii_alphabetic());
        if before_ok && after_ok {
            let rest = text[from..].trim_start_matches([' ', ':', '-', '.', '#', '\u{2013}']);
            let rest = rest
                .trim_start_matches("no")
                .trim_start_matches("No")
                .trim_start_matches([' ', ':', '-', '.']);
            return Some(rest);
        }
    }
    None
}

fn word(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(text.len());
    &text[..end]
}

/// "SC-VSKP", "HYD-BLR", "HYD to BLR": two codes of 2 to 5 capitals.
fn route(text: &str) -> Option<(String, String)> {
    let codes = |s: &str| s.len() >= 2 && s.len() <= 5 && s.chars().all(|c| c.is_ascii_uppercase());
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    for (i, w) in words.iter().enumerate() {
        if let Some((a, b)) = w.split_once('-')
            && codes(a)
            && codes(b)
            && a != "PNR"
        {
            return Some((a.to_owned(), b.to_owned()));
        }
        if *w == "to" && i > 0 && i + 1 < words.len() && codes(words[i - 1]) && codes(words[i + 1])
        {
            return Some((words[i - 1].to_owned(), words[i + 1].to_owned()));
        }
    }
    None
}

/// Reads a train or flight booking. None when the text isn't one.
pub(crate) fn booking_in(body: &str, today: Ymd) -> Option<Booking> {
    if has_one_time_code(body) {
        return None;
    }
    let lower = body.to_lowercase();
    let pnr_text = after(body, &lower, "pnr")?;
    let pnr = word(pnr_text).to_uppercase();
    let all_dates = dates::dates_in(body, today);
    let train_pnr = pnr.len() == 10 && pnr.chars().all(|c| c.is_ascii_digit());
    let (from, to) = route(body).unwrap_or_default();
    let times: Vec<u32> = dates::times_in(body).into_iter().map(|t| t.1).collect();
    if train_pnr {
        let number = ["trn", "train no", "train"]
            .iter()
            .find_map(|m| after(body, &lower, m))
            .map(word)
            .filter(|n| n.len() == 5 && n.chars().all(|c| c.is_ascii_digit()))?
            .to_owned();
        let day = after(body, &lower, "doj")
            .and_then(|t| dates::dates_in(t, today).first().map(|d| d.1))
            .or(all_dates.first().map(|d| d.1))?;
        let departs = ["dep", "dp", "departure"]
            .iter()
            .find_map(|m| after(body, &lower, m))
            .and_then(|t| dates::times_in(t).first().map(|x| x.1))
            .or(times.first().copied());
        let class = ["1A", "2A", "3A", "3E", "SL", "CC", "EC", "2S", "FC"]
            .iter()
            .find(|c| {
                body.split(|ch: char| !ch.is_ascii_alphanumeric())
                    .any(|w| w == **c)
            })
            .map(|c| (*c).to_owned())
            .unwrap_or_default();
        let seats = train_seats(body);
        return Some(Booking {
            mode: TripMode::Train,
            pnr,
            number,
            from,
            to,
            day,
            departs,
            arrives: None,
            seats,
            class,
        });
    }
    // Flights: a 6-letter PNR with a letter in it, an airline's flight number.
    if pnr.len() != 6 || !pnr.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let number = flight_number(body)?;
    if from.is_empty() {
        return None;
    }
    let day = all_dates.first().map(|d| d.1)?;
    let seats = after(body, &lower, "seat")
        .map(word)
        .filter(|s| s.len() <= 4 && s.chars().any(|c| c.is_ascii_digit()))
        .unwrap_or_default()
        .to_uppercase();
    Some(Booking {
        mode: TripMode::Flight,
        pnr,
        number,
        from,
        to,
        day,
        departs: times.first().copied(),
        arrives: times.get(1).copied(),
        seats,
        class: String::new(),
    })
}

/// "S3 45", "B1/23", "CNF/S3/45" in a train text.
fn train_seats(body: &str) -> String {
    let mut seats = Vec::new();
    let words: Vec<&str> = body.split([',', '\n', ';']).map(str::trim).collect();
    for w in words {
        let parts: Vec<&str> = w
            .split(['/', ' '])
            .filter(|p| !p.is_empty() && *p != "CNF")
            .collect();
        if parts.len() == 2 {
            let coach = parts[0];
            let berth = parts[1];
            let coach_ok = coach.len() <= 3
                && coach.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && coach.chars().skip(1).all(|c| c.is_ascii_digit())
                && coach.len() >= 2;
            let berth_ok =
                !berth.is_empty() && berth.len() <= 3 && berth.chars().all(|c| c.is_ascii_digit());
            if coach_ok && berth_ok {
                seats.push(format!("{coach} {berth}"));
            }
        }
    }
    seats.join(", ")
}

/// "6E 5321", "6E-5321", "AI559" for an airline in [`AIRLINES`].
fn flight_number(body: &str) -> Option<String> {
    let up = body.to_uppercase();
    let words: Vec<&str> = up
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    for (i, w) in words.iter().enumerate() {
        for (code, _) in AIRLINES {
            let digits = if *w == *code {
                words.get(i + 1).copied().unwrap_or("")
            } else if let Some(rest) = w.strip_prefix(code) {
                rest.trim_start_matches('-')
            } else {
                continue;
            };
            if (2..=4).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("{code} {digits}"));
            }
        }
    }
    None
}

fn airline(number: &str) -> &'static str {
    let code = number.split(' ').next().unwrap_or("");
    AIRLINES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Flight", |(_, n)| n)
}

/// The text of a booking safe to keep: no line that looks like a code.
fn ticket_text(body: &str) -> String {
    body.lines()
        .filter(|l| !has_one_time_code(l))
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(700)
        .collect()
}

impl RainCore {
    pub(crate) fn keep_booking(
        &self,
        source_ref: &str,
        b: &Booking,
        body: &str,
        source: &str,
        link: Option<&str>,
    ) -> Result<(), RainError> {
        let clock = self.clock();
        let at = |mins: Option<u32>| {
            mins.and_then(|m| clock.parse(&format!("{} {:02}:{:02}", b.day.day(), m / 60, m % 60)))
        };
        let departs = at(b.departs);
        let mut arrives = at(b.arrives);
        if let (Some(d), Some(a)) = (departs, arrives)
            && a < d
        {
            arrives = Some(a + 86_400);
        }
        let key = format!(
            "trip:{}:{}",
            b.pnr.to_lowercase(),
            b.number.replace(' ', "").to_lowercase()
        );
        self.db().execute(
            "INSERT INTO trip (key, mode, pnr, number, origin, dest, day, departs_at, arrives_at,
                               seats, class, ticket, source, source_ref, link, found_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT (key) DO UPDATE SET
               departs_at = coalesce(excluded.departs_at, departs_at),
               arrives_at = coalesce(excluded.arrives_at, arrives_at),
               seats = CASE WHEN excluded.seats != '' THEN excluded.seats ELSE seats END,
               class = CASE WHEN excluded.class != '' THEN excluded.class ELSE class END,
               ticket = excluded.ticket, day = excluded.day",
            params![
                key,
                match b.mode {
                    TripMode::Train => "train",
                    TripMode::Flight => "flight",
                },
                b.pnr,
                b.number,
                b.from,
                b.to,
                b.day.day(),
                departs,
                arrives,
                b.seats,
                b.class,
                ticket_text(body),
                source,
                source_ref,
                link,
                now()
            ],
        )?;
        Ok(())
    }

    /// Read bookings from new texts and the given mail.
    fn trips_from(&self, host: &dyn ToolHost, mail: &[apps::Mail]) -> Result<bool, RainError> {
        let today = self.today();
        let at = now();
        let since = self
            .setting("trips.texts_at".into())?
            .and_then(|s| s.parse::<i64>().ok())
            .map(|s| s - 600)
            .unwrap_or(at - 60 * 86_400);
        let texts = safe_texts(host, since, 3000);
        let on = texts.is_some();
        for t in texts.unwrap_or_default() {
            if let Some(b) = booking_in(&t.body, today) {
                self.keep_booking(&format!("sms:{}", t.id), &b, &t.body, "Texts", None)?;
            }
        }
        if on {
            self.set_setting("trips.texts_at".into(), at.to_string())?;
        }
        for m in mail.iter().filter(|m| !m.key.starts_with("sms:")) {
            let body = format!("{}\n{}", m.subject, m.preview);
            if let Some(b) = booking_in(&body, today) {
                let source = if m.key.starts_with("outlook:") {
                    "Outlook"
                } else {
                    "Gmail"
                };
                self.keep_booking(&m.key, &b, &body, source, m.link.as_deref())?;
            }
        }
        Ok(on)
    }

    fn travel_minutes(&self) -> Result<u32, RainError> {
        Ok(self
            .setting("trips.travel_minutes".into())?
            .and_then(|s| s.parse().ok())
            .unwrap_or(45))
    }

    /// Trips from yesterday on, soonest first, without reading anything new.
    pub(crate) fn trips_list(&self) -> Result<Vec<Trip>, RainError> {
        let clock = self.clock();
        let travel = i64::from(self.travel_minutes()?) * 60;
        let since = now() - 86_400;
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT key, mode, pnr, number, origin, dest, departs_at, arrives_at, seats, class,
                    ticket, source, link, status, live_at, gate, day
               FROM trip WHERE coalesce(departs_at, 0) >= ?1 OR day >= ?2
               ORDER BY coalesce(departs_at, 0), day",
        )?;
        let yesterday = clock.day(since);
        let rows = stmt.query_map(params![since, yesterday], |r| {
            let mode = if r.get::<_, String>(1)? == "flight" {
                TripMode::Flight
            } else {
                TripMode::Train
            };
            let number: String = r.get(3)?;
            let from: String = r.get(4)?;
            let to: String = r.get(5)?;
            let departs_at: Option<i64> = r.get(6)?;
            let status: Option<String> = r.get(13)?;
            let live_at: Option<i64> = r.get(14)?;
            let fresh = live_at.is_some_and(|t| now() - t < 2 * 3_600);
            let title = match mode {
                TripMode::Train => format!("Train {number}, {} to {}", place(&from), place(&to)),
                TripMode::Flight => format!(
                    "{} {number}, {} to {}",
                    airline(&number),
                    place(&from),
                    place(&to)
                ),
            };
            // Indian airports want domestic flyers two hours ahead, three abroad.
            let buffer = match mode {
                TripMode::Train => 30 * 60,
                TripMode::Flight => {
                    let home = |c: &str| PLACES.iter().take(25).any(|(p, _)| *p == c);
                    if home(&from) && home(&to) {
                        2 * 3_600
                    } else {
                        3 * 3_600
                    }
                }
            };
            let check_link = match mode {
                TripMode::Train => "https://enquiry.indianrail.gov.in/mntes/".to_owned(),
                TripMode::Flight => format!(
                    "https://www.google.com/search?q={}+flight+status",
                    number.replace(' ', "")
                ),
            };
            Ok(Trip {
                key: r.get(0)?,
                mode,
                title,
                pnr: r.get(2)?,
                number,
                from,
                to,
                departs_at,
                arrives_at: r.get(7)?,
                seats: r.get(8)?,
                class: r.get(9)?,
                leave_by: departs_at.map(|d| d - buffer - travel),
                status: match (fresh, status, mode) {
                    (true, Some(s), _) => s,
                    (_, _, TripMode::Train) => {
                        "As booked. Live train status isn't open to apps, so check NTES.".into()
                    }
                    (_, _, TripMode::Flight) => {
                        "As booked. Add a flight data key for live status.".into()
                    }
                },
                live: fresh,
                gate: r.get::<_, Option<String>>(15)?.unwrap_or_default(),
                check_link,
                ticket: r.get(10)?,
                source: r.get(11)?,
                link: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Live status for flights in the next day, with the person's own key.
    fn flight_status(&self, host: &dyn ToolHost, trips: &[Trip]) -> Result<(), RainError> {
        let Some(key) = host
            .secret(FLIGHT_KEY.into())
            .filter(|k| !k.trim().is_empty())
        else {
            return Ok(());
        };
        let clock = self.clock();
        let at = now();
        for t in trips.iter().filter(|t| t.mode == TripMode::Flight) {
            let Some(departs) = t.departs_at else {
                continue;
            };
            if departs < at - 3 * 3_600 || departs > at + 30 * 3_600 {
                continue;
            }
            let url = format!(
                "https://aerodatabox.p.rapidapi.com/flights/number/{}/{}",
                t.number.replace(' ', ""),
                clock.day(departs)
            );
            let answer = self
                .http
                .get(&url)
                .header("X-RapidAPI-Key", key.trim())
                .header("X-RapidAPI-Host", "aerodatabox.p.rapidapi.com")
                .call();
            let Ok(response) = answer else {
                continue;
            };
            if response.status().as_u16() != 200 {
                continue;
            }
            let Ok(text) = response.into_body().read_to_string() else {
                continue;
            };
            let Ok(json) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let Some(flight) = json.as_array().and_then(|a| {
                a.iter()
                    .find(|f| f["departure"]["airport"]["iata"].as_str() == Some(t.from.as_str()))
                    .or(a.first())
            }) else {
                continue;
            };
            let (status, gate, revised) = read_flight(flight, departs);
            let db = self.db();
            db.execute(
                "UPDATE trip SET status = ?1, gate = ?2, live_at = ?3,
                    departs_at = coalesce(?4, departs_at) WHERE key = ?5",
                params![status, gate, at, revised, t.key],
            )?;
        }
        Ok(())
    }

    /// Heads-ups: when to leave, and the ticket three hours before.
    pub(crate) fn sync_trip_reminders(&self, trips: &[Trip]) -> Result<bool, RainError> {
        let at = now();
        let clock = self.clock();
        let mut want: Vec<(String, String, i64)> = Vec::new();
        for t in trips {
            let Some(departs) = t.departs_at else {
                continue;
            };
            let seat = if t.seats.is_empty() {
                String::new()
            } else {
                format!(", seat {}", t.seats)
            };
            if let Some(leave) = t.leave_by
                && leave > at
            {
                want.push((
                    format!("{}:leave", t.key),
                    format!(
                        "Leave now for {} {} at {}. PNR {}{seat}",
                        match t.mode {
                            TripMode::Train => "train",
                            TripMode::Flight => "flight",
                        },
                        t.number,
                        clock.hm(departs),
                        t.pnr
                    ),
                    leave,
                ));
            }
            let ticket = departs - 3 * 3_600;
            if ticket > at && t.leave_by.is_none_or(|l| ticket < l - 600) {
                want.push((
                    format!("{}:ticket", t.key),
                    format!(
                        "Your ticket for {}: PNR {}{seat}. It's in Trips.",
                        t.title, t.pnr
                    ),
                    ticket,
                ));
            }
        }
        let db = self.db();
        let have: Vec<(String, i64)> = {
            let mut stmt =
                db.prepare_cached("SELECT id, due_at FROM reminder WHERE id LIKE 'trip:%'")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?
        };
        let mut changed = false;
        for (id, _) in &have {
            if !want.iter().any(|w| &w.0 == id) {
                db.execute("DELETE FROM reminder WHERE id = ?1", params![id])?;
                changed = true;
            }
        }
        for (id, text, due_at) in want {
            if !have.iter().any(|(h, at)| *h == id && *at == due_at) {
                db.execute(
                    "INSERT OR REPLACE INTO reminder (id, text, due_at, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id, text, due_at, at],
                )?;
                changed = true;
            }
        }
        Ok(changed)
    }

    pub(crate) fn trips_overview(&self, host: &dyn ToolHost) -> Result<TripsOverview, RainError> {
        let mail = self.mail_now_and_then(
            host,
            "trips",
            "(PNR OR \"booking confirmed\" OR \"e-ticket\" OR itinerary OR boarding) newer_than:60d",
            "PNR OR itinerary OR e-ticket OR boarding",
            60,
        )?;
        let texts_on = self.trips_from(host, &mail)?;
        let first = self.trips_list()?;
        self.flight_status(host, &first)?;
        let trips = self.trips_list()?;
        if self.sync_trip_reminders(&trips)? {
            host.reminders_changed();
        }
        let mail_on = !self.linked_apps()?.is_empty();
        let has_flight_key = host
            .secret(FLIGHT_KEY.into())
            .is_some_and(|k| !k.trim().is_empty());
        let note = match (texts_on, mail_on) {
            (false, false) => {
                "Turn on reading texts or connect your mail in Connections to find train and flight bookings."
            }
            (true, false) => "From your texts. Connect your mail to catch bookings sent by email.",
            (false, true) => {
                "From your mail. Turn on reading texts to catch IRCTC and airline texts."
            }
            (true, true) => "From your texts and mail.",
        };
        Ok(TripsOverview {
            trips,
            note: note.into(),
            travel_minutes: self.travel_minutes()?,
            has_flight_key,
        })
    }
}

/// Status, terminal and gate, and the new departure time if it moved.
fn read_flight(f: &Value, booked: i64) -> (String, String, Option<i64>) {
    let dep = &f["departure"];
    let revised = dep["revisedTime"]["utc"]
        .as_str()
        .and_then(|t| crate::assist::parse_rfc3339(&t.replace(' ', "T").replace("TZ", "Z")));
    let state = f["status"].as_str().unwrap_or("Unknown");
    let late = revised.map(|r| (r - booked) / 60).unwrap_or(0);
    let status = match state {
        "Canceled" | "CanceledUncertain" => "Cancelled".to_owned(),
        "Departed" | "EnRoute" => "Departed".to_owned(),
        "Landed" | "Arrived" => "Landed".to_owned(),
        "Diverted" => "Diverted".to_owned(),
        "Boarding" => "Boarding".to_owned(),
        "GateClosed" => "Gate closed".to_owned(),
        _ if late >= 10 => format!("Delayed {late} min"),
        _ => "On time".to_owned(),
    };
    let mut gate = Vec::new();
    if let Some(t) = dep["terminal"].as_str() {
        gate.push(format!("Terminal {t}"));
    }
    if let Some(g) = dep["gate"].as_str() {
        gate.push(format!("Gate {g}"));
    }
    (status, gate.join(", "), revised)
}

#[uniffi::export]
impl RainCore {
    /// Trains and flights from yesterday on, from texts and mail, with live
    /// flight status where the person added a key. Reads the network for
    /// mail and flights; call it off the main thread.
    pub fn trips(&self, tools: std::sync::Arc<dyn ToolHost>) -> Result<TripsOverview, RainError> {
        self.trips_overview(tools.as_ref())
    }

    /// How many minutes the person needs to reach the station or airport.
    pub fn set_travel_minutes(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        minutes: u32,
    ) -> Result<(), RainError> {
        self.set_setting(
            "trips.travel_minutes".into(),
            minutes.clamp(5, 240).to_string(),
        )?;
        let trips = self.trips_list()?;
        if self.sync_trip_reminders(&trips)? {
            tools.reminders_changed();
        }
        Ok(())
    }

    /// Forget a trip and its heads-ups.
    pub fn remove_trip(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        key: String,
    ) -> Result<(), RainError> {
        self.db()
            .execute("DELETE FROM trip WHERE key = ?1", params![key])?;
        let trips = self.trips_list()?;
        self.sync_trip_reminders(&trips)?;
        tools.reminders_changed();
        Ok(())
    }
}

/// The name the flight data key is saved under in the phone's secure store.
#[uniffi::export]
pub fn flight_key_secret_name() -> String {
    FLIGHT_KEY.into()
}

impl RainCore {
    /// The `upcoming_trips` tool's answer.
    pub(crate) fn trips_for_model(&self, host: &dyn ToolHost) -> Result<String, String> {
        let o = self.trips_overview(host).map_err(|e| e.to_string())?;
        if o.trips.is_empty() {
            return Ok(format!("No trips coming up. {}", o.note));
        }
        let clock = self.clock();
        let mut out = String::from("Trips, soonest first:\n");
        for t in &o.trips {
            out.push_str(&format!(
                "- {} · PNR {} · departs {} · leave by {} · seats {} · {}{}\n",
                t.title,
                t.pnr,
                t.departs_at
                    .map(|d| clock.local(d))
                    .unwrap_or_else(|| "time not given".into()),
                t.leave_by
                    .map(|d| clock.local(d))
                    .unwrap_or_else(|| "?".into()),
                if t.seats.is_empty() {
                    "not given"
                } else {
                    &t.seats
                },
                t.status,
                if t.gate.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", t.gate)
                }
            ));
        }
        Ok(out)
    }
}

/// The trips tool, offered when texts or mail can be read.
pub(crate) fn trips_tool() -> rain_llm::Tool {
    crate::assist::tool(
        crate::assist::UPCOMING_TRIPS,
        "List the person's upcoming trains and flights, read from booking texts and mail: \
         PNR, times, seats, when to leave, and live flight status when they added a flight \
         data key. Train status is never live. It only reads; it books nothing.",
        serde_json::json!({ "type": "object", "properties": {} }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Ymd = Ymd {
        y: 2026,
        m: 12,
        d: 15,
    };

    #[test]
    fn irctc_texts_become_trains() {
        let b = booking_in(
            "PNR:4123456789,TRN:12728,DOJ:24-12-26,SL,SC-VSKP,DEP:17:35,\nAJAY+1,S3 45,S3 46,\nFare:1250,SC+PG CHGS EXTRA\n-IRCTC",
            TODAY,
        )
        .expect("train");
        assert_eq!(b.mode, TripMode::Train);
        assert_eq!(b.pnr, "4123456789");
        assert_eq!(b.number, "12728");
        assert_eq!((b.from.as_str(), b.to.as_str()), ("SC", "VSKP"));
        assert_eq!(b.day.day(), "2026-12-24");
        assert_eq!(b.departs, Some(17 * 60 + 35));
        assert_eq!(b.seats, "S3 45, S3 46");
        assert_eq!(b.class, "SL");
    }

    #[test]
    fn airline_texts_become_flights() {
        let b = booking_in(
            "Booking confirmed! PNR: QX7T2M. IndiGo 6E 5321 HYD-BLR, 20Dec 08:15-09:30. Seat 12A. Web check-in opens 48 hrs before.",
            TODAY,
        )
        .expect("flight");
        assert_eq!(b.mode, TripMode::Flight);
        assert_eq!(b.pnr, "QX7T2M");
        assert_eq!(b.number, "6E 5321");
        assert_eq!((b.from.as_str(), b.to.as_str()), ("HYD", "BLR"));
        assert_eq!(b.day.day(), "2026-12-20");
        assert_eq!(b.departs, Some(8 * 60 + 15));
        assert_eq!(b.arrives, Some(9 * 60 + 30));
        assert_eq!(b.seats, "12A");
    }

    #[test]
    fn other_texts_are_not_trips() {
        assert!(booking_in("Your order #123 ships on 20 Dec", TODAY).is_none());
        assert!(
            booking_in(
                "OTP 482913 for PNR 4123456789 enquiry. Do not share.",
                TODAY
            )
            .is_none()
        );
    }

    #[test]
    fn flight_status_reads() {
        let f = serde_json::json!({
            "status": "Expected",
            "departure": {
                "airport": { "iata": "HYD" },
                "scheduledTime": { "utc": "2026-12-20 02:45Z" },
                "revisedTime": { "utc": "2026-12-20 03:15Z" },
                "terminal": "1", "gate": "22"
            }
        });
        let booked = crate::assist::parse_rfc3339("2026-12-20T02:45:00Z").expect("time");
        let (status, gate, revised) = read_flight(&f, booked);
        assert_eq!(status, "Delayed 30 min");
        assert_eq!(gate, "Terminal 1, Gate 22");
        assert_eq!(revised, Some(booked + 1_800));
    }
}
