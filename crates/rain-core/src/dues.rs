//! The bills and subscriptions radar: renewals, bills, card dues, EMIs and
//! premiums, read from texts and mail, plus renewals guessed from payments
//! that repeat every month or year. One list, each thing once, with a
//! heads-up a few days before.
//!
//! Plain rules on words, dates and amounts, so it is fast, offline and
//! gives the same answer every time. Nothing here pays anything.

use rusqlite::params;

use crate::dates::{self, Ymd};
use crate::texts::{amount_in, has_one_time_code, rupees, safe_texts};
use crate::{RainCore, RainError, ToolHost, apps, now};

/// What kind of payment is coming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DueKind {
    Subscription,
    Bill,
    Card,
    Loan,
    Insurance,
    Recharge,
}

impl DueKind {
    fn to_db(self) -> &'static str {
        match self {
            Self::Subscription => "subscription",
            Self::Bill => "bill",
            Self::Card => "card",
            Self::Loan => "loan",
            Self::Insurance => "insurance",
            Self::Recharge => "recharge",
        }
    }

    fn from_db(text: &str) -> Self {
        match text {
            "subscription" => Self::Subscription,
            "card" => Self::Card,
            "loan" => Self::Loan,
            "insurance" => Self::Insurance,
            "recharge" => Self::Recharge,
            _ => Self::Bill,
        }
    }

    /// "renews", "is due", "runs out".
    fn verb(self) -> &'static str {
        match self {
            Self::Subscription => "renews",
            Self::Recharge => "runs out",
            _ => "is due",
        }
    }
}

/// One payment coming up.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Due {
    /// Steady for the same payment: its name and day.
    pub key: String,
    /// "Netflix", "Airtel", "HDFC Bank credit card".
    pub name: String,
    pub kind: DueKind,
    /// Paise, when a text or mail said how much.
    pub amount: Option<i64>,
    /// The person's local day, `YYYY-MM-DD`.
    pub due_day: String,
    /// Days from today: 0 today, 1 tomorrow, below 0 already past.
    pub days_left: i64,
    /// "Renews in 3 days · ₹649".
    pub line: String,
    /// Where it was seen: "Texts", "Gmail", "Outlook", "Past payments".
    pub sources: Vec<String>,
    /// Guessed from payments that repeat, not told by anyone.
    pub guessed: bool,
    /// Paid, ticked by the person or seen as a payment.
    pub paid: bool,
    pub link: Option<String>,
}

/// Everything coming up, soonest first.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DuesRadar {
    pub items: Vec<Due>,
    /// What the radar can't see, or what to connect.
    pub note: String,
    /// Whether RAIN gives a heads-up three days before and on the day.
    pub alerts: bool,
}

/// Words that say a payment is coming, not that it happened.
const COMING: &[&str] = &[
    "due on",
    "due date",
    "due by",
    "is due",
    "are due",
    "payable by",
    "pay by",
    "last date",
    "renew",
    "renewal",
    "auto-renew",
    "auto renew",
    "will be charged",
    "will be debited",
    "will be deducted",
    "auto debit",
    "auto-debit",
    "autopay",
    "expires on",
    "expiring on",
    "expire on",
    "will expire",
    "valid till",
    "validity ends",
    "validity expires",
    "next billing",
    "next payment",
    "billing date",
    "emi of",
    "emi due",
    "premium due",
    "premium of",
];

/// Names worth knowing, with their kind. Lowercase words to find, then the
/// name to show.
const KNOWN: &[(&str, &str, DueKind)] = &[
    ("netflix", "Netflix", DueKind::Subscription),
    ("spotify", "Spotify", DueKind::Subscription),
    ("prime video", "Amazon Prime", DueKind::Subscription),
    ("amazon prime", "Amazon Prime", DueKind::Subscription),
    ("prime membership", "Amazon Prime", DueKind::Subscription),
    ("jiohotstar", "JioHotstar", DueKind::Subscription),
    ("hotstar", "JioHotstar", DueKind::Subscription),
    ("youtube premium", "YouTube Premium", DueKind::Subscription),
    ("youtube", "YouTube Premium", DueKind::Subscription),
    ("google one", "Google One", DueKind::Subscription),
    ("icloud", "iCloud+", DueKind::Subscription),
    ("apple music", "Apple Music", DueKind::Subscription),
    ("apple.com/bill", "Apple", DueKind::Subscription),
    ("zee5", "ZEE5", DueKind::Subscription),
    ("sonyliv", "SonyLIV", DueKind::Subscription),
    ("chatgpt", "ChatGPT", DueKind::Subscription),
    ("openai", "ChatGPT", DueKind::Subscription),
    ("claude", "Claude", DueKind::Subscription),
    ("anthropic", "Claude", DueKind::Subscription),
    ("microsoft 365", "Microsoft 365", DueKind::Subscription),
    ("adobe", "Adobe", DueKind::Subscription),
    ("canva", "Canva", DueKind::Subscription),
    (
        "linkedin premium",
        "LinkedIn Premium",
        DueKind::Subscription,
    ),
    ("swiggy one", "Swiggy One", DueKind::Subscription),
    ("zomato gold", "Zomato Gold", DueKind::Subscription),
    ("cult.fit", "cult.fit", DueKind::Subscription),
    ("act fibernet", "ACT Fibernet", DueKind::Bill),
    ("hathway", "Hathway", DueKind::Bill),
    ("tata play", "Tata Play", DueKind::Recharge),
    ("tatasky", "Tata Play", DueKind::Recharge),
    ("tata sky", "Tata Play", DueKind::Recharge),
    ("dish tv", "Dish TV", DueKind::Recharge),
    ("airtel", "Airtel", DueKind::Bill),
    ("jio", "Jio", DueKind::Recharge),
    ("vodafone", "Vi", DueKind::Recharge),
    ("bsnl", "BSNL", DueKind::Bill),
    ("tgspdcl", "Electricity (TGSPDCL)", DueKind::Bill),
    ("tsspdcl", "Electricity (TSSPDCL)", DueKind::Bill),
    ("bescom", "Electricity (BESCOM)", DueKind::Bill),
    ("msedcl", "Electricity (MSEDCL)", DueKind::Bill),
    ("tata power", "Tata Power", DueKind::Bill),
    ("adani electricity", "Adani Electricity", DueKind::Bill),
    ("bses", "BSES", DueKind::Bill),
    ("electricity", "Electricity", DueKind::Bill),
    ("mahanagar gas", "Mahanagar Gas", DueKind::Bill),
    ("water bill", "Water", DueKind::Bill),
    ("lic ", "LIC", DueKind::Insurance),
    ("lic of india", "LIC", DueKind::Insurance),
    ("hdfc life", "HDFC Life", DueKind::Insurance),
    ("icici prudential", "ICICI Prudential", DueKind::Insurance),
    ("star health", "Star Health", DueKind::Insurance),
    ("max life", "Max Life", DueKind::Insurance),
];

/// SMS sender ids ("AX-HDFCBK") to names.
const SENDERS: &[(&str, &str)] = &[
    ("hdfcbk", "HDFC Bank"),
    ("icicib", "ICICI Bank"),
    ("icicit", "ICICI Bank"),
    ("sbicrd", "SBI Card"),
    ("sbiinb", "SBI"),
    ("sbipsg", "SBI"),
    ("axisbk", "Axis Bank"),
    ("kotakb", "Kotak"),
    ("idfcfb", "IDFC First"),
    ("yesbnk", "Yes Bank"),
    ("indusb", "IndusInd"),
    ("amexin", "Amex"),
    ("airtel", "Airtel"),
    ("jiopay", "Jio"),
    ("jioinf", "Jio"),
    ("vicare", "Vi"),
    ("actbrd", "ACT Fibernet"),
    ("tplay", "Tata Play"),
    ("licind", "LIC"),
];

/// What one text or mail says is coming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub name: String,
    pub kind: DueKind,
    pub amount: Option<i64>,
    pub day: Ymd,
}

/// A name from who sent it: "AX-HDFCBK" becomes "HDFC Bank", a mail's
/// "Netflix <info@account.netflix.com>" becomes "Netflix".
fn sender_name(from: &str) -> String {
    let lower = from.to_lowercase();
    if let Some((_, name)) = SENDERS.iter().find(|(id, _)| lower.contains(id)) {
        return (*name).to_owned();
    }
    let plain = from
        .split('<')
        .next()
        .unwrap_or(from)
        .trim()
        .trim_matches('"');
    // "VM-ABCDEF" style ids: keep the part after the dash.
    let plain = match plain.split_once('-') {
        Some((head, tail)) if head.len() == 2 && head.chars().all(|c| c.is_ascii_uppercase()) => {
            tail
        }
        _ => plain,
    };
    plain.chars().take(40).collect::<String>().trim().to_owned()
}

/// Reads one text or mail. None when it doesn't tell of a payment coming.
pub(crate) fn due_in(from: &str, body: &str, today: Ymd) -> Option<Found> {
    if has_one_time_code(body) {
        return None;
    }
    let lower = body.to_lowercase();
    let cue = COMING.iter().filter_map(|w| lower.find(w)).min()?;
    let all = dates::dates_in(body, today);
    // The first date from a little before the cue on, else any date.
    let day = all
        .iter()
        .find(|(at, _)| *at + 40 >= cue)
        .or(all.first())
        .map(|(_, d)| *d)?;
    let from_today = dates::ordinal(day) - dates::ordinal(today);
    if !(-3..=120).contains(&from_today) {
        return None;
    }
    let who = format!("{} {lower}", from.to_lowercase());
    let known = KNOWN.iter().find(|(word, _, _)| who.contains(word));
    let card = lower.contains("credit card")
        || (lower.contains("card")
            && (lower.contains("total amount due")
                || lower.contains("total amt due")
                || lower.contains("min amt")
                || lower.contains("minimum amount")));
    let (name, kind) = if card {
        let bank = sender_name(from);
        let bank = bank.trim_end_matches(" Card").to_owned();
        (format!("{bank} credit card"), DueKind::Card)
    } else if lower.contains("emi") || lower.contains("loan") {
        (format!("{} loan EMI", sender_name(from)), DueKind::Loan)
    } else if let Some((_, name, kind)) = known {
        let kind = if lower.contains("premium") && *kind == DueKind::Bill {
            DueKind::Insurance
        } else {
            *kind
        };
        ((*name).to_owned(), kind)
    } else {
        let kind = if lower.contains("premium") || lower.contains("policy") {
            DueKind::Insurance
        } else if lower.contains("subscription")
            || lower.contains("membership")
            || lower.contains("renew")
        {
            DueKind::Subscription
        } else if lower.contains("recharge") || lower.contains("validity") {
            DueKind::Recharge
        } else {
            DueKind::Bill
        };
        (sender_name(from), kind)
    };
    if name.chars().filter(char::is_ascii_alphabetic).count() < 2 {
        return None;
    }
    Some(Found {
        name,
        kind,
        amount: amount_in(&lower),
        day,
    })
}

/// The same payment's name, however it was written.
pub(crate) fn norm(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// Two names for the same payee: one holds the other ("Airtel" and
/// "Airtel Xstream"), or they share a first word of 4 letters or more.
pub(crate) fn same_payee(a: &str, b: &str) -> bool {
    let (na, nb) = (norm(a), norm(b));
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na.contains(&nb) || nb.contains(&na) {
        return true;
    }
    let first = |s: &str| s.split_whitespace().next().unwrap_or("").to_lowercase();
    let (fa, fb) = (first(a), first(b));
    fa.len() >= 4 && fa == fb
}

impl RainCore {
    /// Keep what new texts say is coming. Returns false when reading texts is off.
    fn dues_from_texts(&self, host: &dyn ToolHost) -> Result<bool, RainError> {
        let at = now();
        let since = self
            .setting("dues.texts_at".into())?
            .and_then(|s| s.parse::<i64>().ok())
            .map(|s| s - 600)
            .unwrap_or(at - 60 * 86_400);
        let Some(texts) = safe_texts(host, since, 3000) else {
            return Ok(false);
        };
        let today = self.today();
        {
            let mut db = self.db();
            let tx = db.transaction()?;
            for t in &texts {
                if let Some(f) = due_in(&t.from, &t.body, today) {
                    keep(&tx, &format!("sms:{}", t.id), &f, "Texts", None, t.at)?;
                }
            }
            tx.commit()?;
        }
        self.set_setting("dues.texts_at".into(), at.to_string())?;
        Ok(true)
    }

    /// Keep what mail says is coming. `source` is "Gmail" or "Outlook".
    pub(crate) fn dues_from_mail(&self, mail: &[apps::Mail]) -> Result<(), RainError> {
        let today = self.today();
        let mut db = self.db();
        let tx = db.transaction()?;
        for m in mail.iter().filter(|m| !m.key.starts_with("sms:")) {
            let body = format!("{}\n{}", m.subject, m.preview);
            if let Some(f) = due_in(&m.from, &body, today) {
                let source = if m.key.starts_with("outlook:") {
                    "Outlook"
                } else {
                    "Gmail"
                };
                keep(&tx, &m.key, &f, source, m.link.as_deref(), m.at)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn today(&self) -> Ymd {
        let clock = self.clock();
        dates::parse_day(&clock.day(now())).unwrap_or(Ymd {
            y: 2026,
            m: 1,
            d: 1,
        })
    }

    /// The radar from what's kept, without reading anything new.
    pub(crate) fn dues_list(&self) -> Result<Vec<Due>, RainError> {
        let today = self.today();
        let today_n = dates::ordinal(today);
        let db = self.db();
        let mut found: Vec<(Found, String, Option<String>)> = Vec::new();
        {
            let mut stmt = db.prepare_cached(
                "SELECT name, kind, amount, due_day, source, link FROM due_found
                 WHERE due_day >= ?1 ORDER BY due_day, found_at DESC",
            )?;
            let earliest = Ymd::from_ordinal(today_n - 3).day();
            let rows = stmt.query_map(params![earliest], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })?;
            for row in rows {
                let (name, kind, amount, day, source, link) = row?;
                let Some(day) = dates::parse_day(&day) else {
                    continue;
                };
                found.push((
                    Found {
                        name,
                        kind: DueKind::from_db(&kind),
                        amount,
                        day,
                    },
                    source,
                    link,
                ));
            }
        }
        // Payments that repeat: the next one is a guess.
        let payments: Vec<(i64, i64, String)> = {
            let mut stmt = db.prepare_cached(
                "SELECT at, amount, merchant FROM txn
                 WHERE kind = 'spent' AND merchant != '' AND at >= ?1 ORDER BY at",
            )?;
            stmt.query_map(params![now() - 400 * 86_400], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<_, _>>()?
        };
        let clock = self.clock();
        for g in repeating(&payments) {
            let next_at = g.last_at + g.every_days * 86_400;
            let Some(day) = dates::parse_day(&clock.day(next_at)) else {
                continue;
            };
            let ahead = dates::ordinal(day) - today_n;
            if !(0..=45).contains(&ahead) {
                continue;
            }
            let known = KNOWN
                .iter()
                .find(|(w, _, _)| g.name.to_lowercase().contains(w.trim()));
            if known.is_none() && g.count < 3 {
                continue;
            }
            found.push((
                Found {
                    name: known.map_or(g.name.clone(), |k| k.1.to_owned()),
                    kind: known.map_or(DueKind::Subscription, |k| k.2),
                    amount: Some(g.amount),
                    day,
                },
                "Past payments".to_owned(),
                None,
            ));
        }

        // One payment, however many places told of it.
        let mut items: Vec<Due> = Vec::new();
        for (f, source, link) in found {
            let n = dates::ordinal(f.day);
            let window = if source == "Past payments" { 7 } else { 3 };
            if let Some(same) = items.iter_mut().find(|d| {
                same_payee(&d.name, &f.name)
                    && dates::parse_day(&d.due_day)
                        .is_some_and(|x| (dates::ordinal(x) - n).abs() <= window)
            }) {
                if !same.sources.contains(&source) {
                    same.sources.push(source.clone());
                }
                if source != "Past payments" {
                    same.guessed = false;
                }
                if same.amount.is_none() {
                    same.amount = f.amount;
                }
                if same.link.is_none() {
                    same.link = link;
                }
                continue;
            }
            items.push(Due {
                key: format!("due:{}:{}", norm(&f.name), f.day.day()),
                name: f.name,
                kind: f.kind,
                amount: f.amount,
                due_day: f.day.day(),
                days_left: n - today_n,
                line: String::new(),
                guessed: source == "Past payments",
                sources: vec![source],
                paid: false,
                link,
            });
        }

        // Paid: ticked, or a payment to the same payee seen near the day.
        let ticked: Vec<String> = {
            let mut stmt = db.prepare_cached("SELECT key FROM due_paid")?;
            stmt.query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        for d in &mut items {
            let start = clock
                .day_start(&d.due_day)
                .unwrap_or(0)
                .saturating_sub(12 * 86_400);
            let seen = payments.iter().any(|(at, amount, merchant)| {
                *at >= start
                    && same_payee(merchant, &d.name)
                    && d.amount.is_none_or(|a| (a - amount).abs() * 50 <= a.max(1))
            });
            d.paid = ticked.contains(&d.key) || (seen && !d.guessed);
            d.line = line(d);
        }
        items.retain(|d| d.days_left >= 0 || !d.paid);
        items.sort_by(|a, b| (a.paid, &a.due_day).cmp(&(b.paid, &b.due_day)));
        Ok(items)
    }

    /// Give a heads-up three days before and on the morning of each
    /// payment that isn't paid, as reminders. Returns true when any changed.
    pub(crate) fn sync_due_reminders(&self, items: &[Due]) -> Result<bool, RainError> {
        let on = self.setting("dues.alerts".into())?.as_deref() != Some("off");
        let clock = self.clock();
        let at = now();
        let mut want: Vec<(String, String, i64)> = Vec::new();
        if on {
            for d in items.iter().filter(|d| !d.paid && !d.guessed) {
                let Some(start) = clock.day_start(&d.due_day) else {
                    continue;
                };
                let money = d
                    .amount
                    .map(|a| format!(", {}", rupees(a)))
                    .unwrap_or_default();
                let early = start - 3 * 86_400 + 9 * 3_600;
                if early > at {
                    want.push((
                        format!("{}:3", d.key),
                        format!("{} {} in 3 days{money}", d.name, d.kind.verb()),
                        early,
                    ));
                }
                let morning = start + 9 * 3_600;
                if morning > at {
                    want.push((
                        format!("{}:0", d.key),
                        format!("{} {} today{money}", d.name, d.kind.verb()),
                        morning,
                    ));
                }
            }
        }
        let db = self.db();
        let have: Vec<String> = {
            let mut stmt = db.prepare_cached("SELECT id FROM reminder WHERE id LIKE 'due:%'")?;
            stmt.query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        let mut changed = false;
        for id in &have {
            if !want.iter().any(|w| &w.0 == id) {
                db.execute("DELETE FROM reminder WHERE id = ?1", params![id])?;
                changed = true;
            }
        }
        for (id, text, due_at) in want {
            if !have.contains(&id) {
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
}

/// "Renews in 3 days · ₹649", "Due today", "Was due yesterday".
fn line(d: &Due) -> String {
    let when = match (d.paid, d.days_left) {
        (true, _) => "Paid".to_owned(),
        (_, 0) => format!("{} today", cap(d.kind.verb())),
        (_, 1) => format!("{} tomorrow", cap(d.kind.verb())),
        (_, n) if n > 1 => format!("{} in {n} days", cap(d.kind.verb())),
        (_, -1) => "Was due yesterday".to_owned(),
        (_, n) => format!("Was due {} days ago", -n),
    };
    let when = if d.guessed {
        format!("{when}, going by past payments")
    } else {
        when
    };
    match d.amount {
        Some(a) => format!("{when} · {}", rupees(a)),
        None => when,
    }
}

fn cap(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

pub(crate) fn keep(
    tx: &rusqlite::Transaction<'_>,
    source_ref: &str,
    f: &Found,
    source: &str,
    link: Option<&str>,
    at: i64,
) -> Result<(), RainError> {
    tx.execute(
        "INSERT OR REPLACE INTO due_found
           (source_ref, name, kind, amount, due_day, source, link, found_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            source_ref,
            f.name,
            f.kind.to_db(),
            f.amount,
            f.day.day(),
            source,
            link,
            at
        ],
    )?;
    Ok(())
}

/// Payments to one payee that come back on a beat.
struct Repeat {
    name: String,
    amount: i64,
    last_at: i64,
    every_days: i64,
    count: usize,
}

/// Payees paid about the same amount every month or every year.
fn repeating(payments: &[(i64, i64, String)]) -> Vec<Repeat> {
    let mut by: Vec<(String, Vec<(i64, i64)>)> = Vec::new();
    for (at, amount, merchant) in payments {
        let key = norm(merchant);
        if key.len() < 3 {
            continue;
        }
        match by.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push((*at, *amount)),
            None => by.push((key, vec![(*at, *amount)])),
        }
    }
    let mut out = Vec::new();
    for (key, list) in by {
        if list.len() < 2 {
            continue;
        }
        let gaps: Vec<i64> = list
            .windows(2)
            .map(|w| (w[1].0 - w[0].0) / 86_400)
            .collect();
        let mut sorted = gaps.clone();
        sorted.sort_unstable();
        let mid = sorted[sorted.len() / 2];
        let every = if (26..=35).contains(&mid) {
            30
        } else if (350..=380).contains(&mid) {
            365
        } else {
            continue;
        };
        if gaps.iter().any(|g| (g - mid).abs() > 6 && every == 30) {
            continue;
        }
        let last = *list.last().expect("two or more");
        let steady = list
            .iter()
            .all(|(_, a)| (a - last.1).abs() * 10 <= last.1.max(1));
        if !steady {
            continue;
        }
        let name = payments
            .iter()
            .rev()
            .find(|p| norm(&p.2) == key)
            .map(|p| p.2.clone())
            .unwrap_or(key);
        out.push(Repeat {
            name,
            amount: last.1,
            last_at: last.0,
            every_days: if every == 30 { mid } else { 365 },
            count: list.len(),
        });
    }
    out
}

impl Ymd {
    pub(crate) fn from_ordinal(n: i64) -> Ymd {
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
}

impl RainCore {
    /// Mail matching a search, at most every 12 hours per `what`, going
    /// `days` back. Empty when no mail is connected or it isn't time yet.
    pub(crate) fn mail_now_and_then(
        &self,
        host: &dyn ToolHost,
        what: &str,
        google: &str,
        microsoft: &str,
        days: i64,
    ) -> Result<Vec<apps::Mail>, RainError> {
        let at = now();
        let key = format!("{what}.mail_at");
        let last = self
            .setting(key.clone())?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if at - last < 12 * 3_600 {
            return Ok(Vec::new());
        }
        let mut mail = Vec::new();
        for kind in self.linked_apps()? {
            let q = match kind {
                apps::AppKind::Google => google,
                apps::AppKind::Microsoft => microsoft,
            };
            // A failed read is tried again next time.
            if let Ok(found) = self.app_mail(kind, host, Some(q), at - days * 86_400, 30) {
                mail.extend(found);
            } else {
                return Ok(mail);
            }
        }
        self.set_setting(key, at.to_string())?;
        Ok(mail)
    }

    pub(crate) fn dues_radar(&self, host: &dyn ToolHost) -> Result<DuesRadar, RainError> {
        let mail = self.mail_now_and_then(
            host,
            "dues",
            "subject:(renew OR renewal OR \"due date\" OR \"payment due\" OR subscription OR premium OR bill OR statement)",
            "renewal OR subscription OR due OR premium OR bill OR statement",
            45,
        )?;
        self.dues_from_mail(&mail)?;
        let texts_on = self.dues_from_texts(host)?;
        self.sync_texts(host)?;
        let items = self.dues_list()?;
        if self.sync_due_reminders(&items)? {
            host.reminders_changed();
        }
        let mail_on = !self.linked_apps()?.is_empty();
        let name = self.assistant_name().unwrap_or_else(|_| "RAIN".into());
        let none = format!(
            "Turn on reading texts or connect your mail in Connections, so {name} can spot bills and renewals."
        );
        let note = match (texts_on, mail_on) {
            (false, false) => none.as_str(),
            (false, true) => {
                "From your mail. Turn on reading texts to catch bank and phone bills too."
            }
            (true, false) => "From your texts. Connect your mail to catch renewals sent by email.",
            (true, true) => "From your texts and mail, and payments that repeat.",
        };
        Ok(DuesRadar {
            items,
            note: note.into(),
            alerts: self.setting("dues.alerts".into())?.as_deref() != Some("off"),
        })
    }
}

#[uniffi::export]
impl RainCore {
    /// Bills, renewals and dues coming up, soonest first, from texts, mail
    /// read so far and payments that repeat. Reads new texts (cheap); call
    /// [`RainCore::refresh_brief`] to bring in new mail.
    pub fn dues(&self, tools: std::sync::Arc<dyn ToolHost>) -> Result<DuesRadar, RainError> {
        self.dues_radar(tools.as_ref())
    }

    /// Mark a payment paid, or not.
    pub fn set_due_paid(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        key: String,
        paid: bool,
    ) -> Result<(), RainError> {
        {
            let db = self.db();
            if paid {
                db.execute(
                    "INSERT OR IGNORE INTO due_paid (key, at) VALUES (?1, ?2)",
                    params![key, now()],
                )?;
            } else {
                db.execute("DELETE FROM due_paid WHERE key = ?1", params![key])?;
            }
        }
        let items = self.dues_list()?;
        if self.sync_due_reminders(&items)? {
            tools.reminders_changed();
        }
        Ok(())
    }

    /// Turn the heads-ups before a payment on or off.
    pub fn set_due_alerts(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        on: bool,
    ) -> Result<(), RainError> {
        self.set_setting("dues.alerts".into(), if on { "on" } else { "off" }.into())?;
        let items = self.dues_list()?;
        if self.sync_due_reminders(&items)? {
            tools.reminders_changed();
        }
        Ok(())
    }
}

impl RainCore {
    /// The `upcoming_bills` tool's answer.
    pub(crate) fn dues_for_model(&self, host: &dyn ToolHost) -> Result<String, String> {
        let radar = self.dues_radar(host).map_err(|e| e.to_string())?;
        if radar.items.is_empty() {
            return Ok(format!("No bills or renewals coming up. {}", radar.note));
        }
        let mut out = String::from("Bills and renewals, soonest first:\n");
        for d in &radar.items {
            out.push_str(&format!(
                "- {} · {} · {} · seen in {}\n",
                d.name,
                d.due_day,
                d.line,
                d.sources.join(", ")
            ));
        }
        out.push_str(&radar.note);
        Ok(out)
    }
}

/// The bills tool, offered when texts or mail can be read.
pub(crate) fn bills_tool() -> rain_llm::Tool {
    crate::assist::tool(
        crate::assist::UPCOMING_BILLS,
        "List the bills, subscription renewals, credit card dues, EMIs and premiums coming \
         up, read from the person's texts and mail and from payments that repeat: name, day, \
         amount and where each was seen. Use it for questions like \"what renews this week\" \
         or \"when is my card bill due\". It only reads; it never pays.",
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
    fn renewals_and_bills_are_read() {
        let f = due_in(
            "Netflix <info@mailer.netflix.com>",
            "Your Netflix membership will renew on 18 December 2026 for Rs 649.",
            TODAY,
        )
        .expect("netflix");
        assert_eq!(f.name, "Netflix");
        assert_eq!(f.kind, DueKind::Subscription);
        assert_eq!(f.amount, Some(64_900));
        assert_eq!(f.day.day(), "2026-12-18");

        let f = due_in(
            "AX-HDFCBK",
            "Statement for HDFC Bank Credit Card XX1234: Total Amt Due Rs 12,345.00, Min Amt Due Rs 620. Due date 05-Jan-27.",
            TODAY,
        )
        .expect("card");
        assert_eq!(f.name, "HDFC Bank credit card");
        assert_eq!(f.kind, DueKind::Card);
        assert_eq!(f.amount, Some(1_234_500));
        assert_eq!(f.day.day(), "2027-01-05");

        let f = due_in(
            "VM-AIRTEL",
            "Dear customer, your Airtel bill of Rs.599 is due on 20/12/2026. Pay now to avoid late fee.",
            TODAY,
        )
        .expect("airtel");
        assert_eq!(f.name, "Airtel");
        assert_eq!(f.day.day(), "2026-12-20");

        // A payment that already happened says nothing about one coming.
        assert!(
            due_in(
                "AX-HDFCBK",
                "Rs 649 debited from a/c XX1234 to Netflix on 15-12-26.",
                TODAY
            )
            .is_none()
        );
        // A code never gets read.
        assert!(
            due_in(
                "JM-JIOPAY",
                "Your OTP is 482913. Plan expires on 20/12/2026.",
                TODAY
            )
            .is_none()
        );
    }

    #[test]
    fn monthly_payments_become_a_guess() {
        let day = 86_400;
        let start = 1_765_000_000;
        let pay = vec![
            (start, 64_900, "Netflix".to_owned()),
            (start + 30 * day, 64_900, "Netflix".to_owned()),
            (start + 61 * day, 64_900, "NETFLIX".to_owned()),
            (start + 5 * day, 25_000, "Ravi".to_owned()),
            (start + 50 * day, 9_000, "Ravi".to_owned()),
        ];
        let r = repeating(&pay);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].amount, 64_900);
        assert_eq!(r[0].count, 3);
    }

    #[test]
    fn days_round_trip() {
        for n in [0, 20_000, 20_437, 21_000] {
            assert_eq!(dates::ordinal(Ymd::from_ordinal(n)), n);
        }
    }

    #[test]
    fn same_payee_across_spellings() {
        assert!(same_payee("Airtel", "Airtel Xstream"));
        assert!(same_payee("HDFC Bank credit card", "HDFC Bank card"));
        assert!(!same_payee("Jio", "Netflix"));
    }
}
