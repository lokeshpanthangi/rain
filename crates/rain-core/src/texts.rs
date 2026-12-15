//! Text messages (SMS) the phone lets RAIN read. Android only, off until the
//! person turns it on. Reading only: RAIN never sends a text. Messages that
//! carry a one-time code are dropped before anything else sees them, so a
//! code never reaches a model, a task, the brief or memory.

use rusqlite::params;

use crate::{RainCore, RainError, ToolHost, apps, assist, now};

/// One text message from the phone's inbox.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextMessage {
    /// The phone's own id for the message, steady across reads.
    pub id: String,
    /// Who sent it: a contact name, a number or a sender id like "AX-HDFCBK".
    pub from: String,
    pub body: String,
    /// Unix seconds.
    pub at: i64,
}

/// Words that mark a message as carrying a sign-in or payment code.
const CODE_WORDS: &[&str] = &[
    "otp",
    "one time",
    "one-time",
    "verification",
    "verify",
    "security code",
    "passcode",
    "pass code",
    "login code",
    "log in code",
    "sign-in code",
    "sign in code",
    "auth code",
    "authentication",
    "your code",
    "code is",
    "code:",
    "do not share",
    "don't share",
    "never share",
    "pin is",
    "mpin",
    "2fa",
];

/// True when `body` looks like it carries a one-time code. Errs on the side
/// of dropping: a message with code words and a run of 4 to 8 digits goes.
pub(crate) fn has_one_time_code(body: &str) -> bool {
    let lower = body.to_lowercase();
    let worded = CODE_WORDS.iter().any(|w| lower.contains(w));
    if !worded {
        return false;
    }
    let mut run = 0usize;
    let mut found = false;
    for c in lower.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            run += 1;
        } else {
            if (4..=8).contains(&run) {
                found = true;
            }
            run = 0;
        }
    }
    found
}

/// The messages the host gives, newest first, without any carrying a code.
/// None when reading texts is off or not possible on this phone.
pub(crate) fn safe_texts(host: &dyn ToolHost, since: i64, limit: u32) -> Option<Vec<TextMessage>> {
    if !host.can_read_texts() {
        return None;
    }
    let mut texts: Vec<TextMessage> = host
        .text_messages(since, limit)
        .into_iter()
        .filter(|t| t.at >= since && !t.body.trim().is_empty() && !has_one_time_code(&t.body))
        .collect();
    texts.sort_by_key(|t| std::cmp::Reverse(t.at));
    Some(texts)
}

/// Texts as mail-shaped items, so the brief reads both the same way.
pub(crate) fn as_mail(texts: &[TextMessage]) -> Vec<apps::Mail> {
    texts
        .iter()
        .map(|t| apps::Mail {
            key: format!("sms:{}", t.id),
            from: t.from.clone(),
            address: String::new(),
            subject: "Text message".into(),
            at: t.at,
            preview: t.body.chars().take(600).collect(),
            link: None,
        })
        .collect()
}

impl RainCore {
    /// The `search_texts` tool: newest matching texts, one per line.
    pub(crate) fn search_texts_for_model(
        &self,
        host: &dyn ToolHost,
        query: Option<&str>,
        group: Option<&str>,
        days: i64,
    ) -> Result<String, String> {
        let group = group.and_then(TextGroup::from_word);
        let since = now() - days.clamp(1, 60) * 86_400;
        let Some(texts) = safe_texts(host, since, 400) else {
            return Err("Reading texts is off. The person can turn it on in Connections.".into());
        };
        let words: Vec<String> = query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| {
                q.to_lowercase()
                    .split_whitespace()
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let clock = self.clock();
        let found: Vec<String> = texts
            .iter()
            .filter(|t| {
                let hay = format!("{} {}", t.from, t.body).to_lowercase();
                words.iter().all(|w| hay.contains(w))
                    && group.is_none_or(|g| group_of(&t.from, &t.body) == g)
            })
            .take(20)
            .map(|t| {
                format!(
                    "- {} · {} · from {}: {}",
                    clock.local(t.at),
                    group_of(&t.from, &t.body).title(),
                    t.from,
                    t.body
                        .chars()
                        .take(300)
                        .collect::<String>()
                        .replace('\n', " ")
                )
            })
            .collect();
        if found.is_empty() {
            return Ok("No texts match.".into());
        }
        Ok(format!(
            "Texts (newest first; messages with one-time codes are never shown):\n{}",
            found.join("\n")
        ))
    }
}

/// The tool, offered only when reading texts is on.
pub(crate) fn text_tools() -> Vec<rain_llm::Tool> {
    vec![
        spend_tool(),
        assist::tool(
            assist::SEARCH_TEXTS,
            "Search the text messages (SMS) on the person's phone and get the newest matching \
         ones: sender, time and the message. Leave `query` empty for the newest. Reading \
         only; RAIN can't send texts. Messages with one-time codes are never returned.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to look for, like a sender or a word in the text" },
                    "group": { "type": "string", "enum": ["spending", "money in", "bills and dues", "deliveries", "offers", "people", "other"], "description": "Only texts of this group" },
                    "days": { "type": "integer", "minimum": 1, "maximum": 60, "description": "How far back, 7 if left out" }
                }
            }),
        ),
    ]
}

/// The groups texts are sorted into. Messages with one-time codes are kept
/// out of every group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum TextGroup {
    /// Money that left an account: debits, UPI payments, card spends.
    Spending,
    /// Money that came in: credits, refunds, salary.
    Income,
    /// Bills, dues, EMIs, recharges and statements.
    Bills,
    /// Orders, shipping and deliveries.
    Deliveries,
    /// Offers, sales and promotions.
    Offers,
    /// Texts from people.
    Personal,
    Other,
}

impl TextGroup {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Spending => "Spending",
            Self::Income => "Money in",
            Self::Bills => "Bills and dues",
            Self::Deliveries => "Deliveries",
            Self::Offers => "Offers",
            Self::Personal => "People",
            Self::Other => "Other",
        }
    }

    fn all() -> [Self; 7] {
        [
            Self::Spending,
            Self::Income,
            Self::Bills,
            Self::Deliveries,
            Self::Personal,
            Self::Offers,
            Self::Other,
        ]
    }

    fn from_word(word: &str) -> Option<Self> {
        let w = word.trim().to_lowercase();
        Self::all()
            .into_iter()
            .find(|g| g.title().to_lowercase() == w || format!("{g:?}").to_lowercase() == w)
    }
}

/// One text in a group, with what was read from it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextItem {
    pub id: String,
    pub from: String,
    pub body: String,
    pub at: i64,
    /// For money texts: the amount in paise (hundredths of a rupee).
    pub amount: Option<i64>,
    /// For money texts: the shop or person, when the text names one.
    pub merchant: Option<String>,
    /// For money texts: the category, like "Food" or "Shopping".
    pub category: Option<String>,
}

/// Texts of one group, newest first.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextGroupList {
    pub group: TextGroup,
    pub title: String,
    pub count: u32,
    pub items: Vec<TextItem>,
}

/// The phone's texts, grouped.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextsOverview {
    /// False when reading texts is off or the phone can't share them.
    pub on: bool,
    pub groups: Vec<TextGroupList>,
    /// Messages with one-time codes that were left out.
    pub hidden_codes: u32,
}

/// Which stretch of time a spend summary covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SpendPeriod {
    Today,
    /// The last 7 days, today included.
    Week,
    /// This calendar month so far.
    Month,
    LastMonth,
}

/// One row of a spend summary: a category or a shop.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpendLine {
    pub name: String,
    /// Paise.
    pub amount: i64,
    pub count: u32,
}

/// Where the money went, from bank and UPI texts.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpendSummary {
    pub period: SpendPeriod,
    /// "This month", "Today", ...
    pub label: String,
    /// Paise spent.
    pub spent: i64,
    /// Paise received.
    pub received: i64,
    pub count: u32,
    pub by_category: Vec<SpendLine>,
    /// The shops and people paid most, at most 8.
    pub by_merchant: Vec<SpendLine>,
    /// What the numbers can't see.
    pub note: String,
}

/// Money read from one text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Txn {
    pub amount: i64,
    pub spent: bool,
    pub merchant: String,
    pub account: String,
    pub category: &'static str,
}

const DEBIT_WORDS: &[&str] = &[
    "debited",
    "spent",
    "sent rs",
    "sent inr",
    "sent ₹",
    "paid",
    "withdrawn",
    "purchase",
    "debit",
    "transferred to",
    "payment of",
];
const CREDIT_WORDS: &[&str] = &["credited", "received", "deposited", "refund", "credit of"];
/// Words that mean money hasn't moved yet, or didn't.
const NOT_YET: &[&str] = &[
    "will be debited",
    "will be deducted",
    "is due",
    "due on",
    "due date",
    "requested",
    "request of",
    "collect request",
    "declined",
    "failed",
    "unsuccessful",
    "insufficient",
    "mandate",
    "reminder",
    "minimum amount",
    "min amt",
    "total amt due",
];

/// First amount in rupees after "rs", "inr" or "₹", in paise. Amounts right
/// after "bal" or "limit" (balances) are skipped.
pub(crate) fn amount_in(lower: &str) -> Option<i64> {
    let markers = ["rs.", "rs ", "rs:", "inr", "₹", "rs"];
    let mut best: Option<(usize, i64)> = None;
    for m in markers {
        let mut from = 0;
        while let Some(found) = lower[from..].find(m) {
            let pos = from + found;
            from = pos + m.len();
            // "rs" inside a word, like "hours", isn't money.
            if m == "rs" && lower[..pos].chars().last().is_some_and(char::is_alphabetic) {
                continue;
            }
            let before = &lower[pos.saturating_sub(24)..pos];
            if before.contains("bal") || before.contains("limit") {
                continue;
            }
            let rest = lower[from..].trim_start_matches([' ', '.', ':']);
            let mut text = String::new();
            for c in rest.chars() {
                if c.is_ascii_digit() || (c == '.' && !text.contains('.')) {
                    text.push(c);
                } else if c == ',' && !text.is_empty() {
                    continue;
                } else {
                    break;
                }
            }
            let text = text.trim_end_matches('.');
            if text.is_empty() {
                continue;
            }
            let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
            let rupees: i64 = whole.parse().ok()?;
            let paise: i64 = format!("{frac:0<2}")[..2].parse().unwrap_or(0);
            let value = rupees * 100 + paise;
            if value > 0 && best.is_none_or(|(p, _)| pos < p) {
                best = Some((pos, value));
            }
            break;
        }
    }
    best.map(|(_, v)| v)
}

fn first_of(lower: &str, words: &[&str]) -> Option<usize> {
    words.iter().filter_map(|w| lower.find(w)).min()
}

/// Last digits of the account or card a text names, like "1234".
fn account_in(body: &str) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if matches!(chars[i], 'x' | 'X' | '*') {
            let mut j = i;
            while j < chars.len() && matches!(chars[j], 'x' | 'X' | '*') {
                j += 1;
            }
            let start = j;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let lone =
                start - i == 1 && (i == 0 || !chars[i - 1].is_alphanumeric()) && j - start == 4;
            if j - start >= 3 && (start - i >= 2 || chars[i] == '*' || lone) {
                let digits: String = chars[start..j].iter().collect();
                return digits[digits.len().saturating_sub(4)..].to_owned();
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    String::new()
}

/// Who the money went to (or came from), when the text says.
fn merchant_in(body: &str, lower: &str, spent: bool) -> String {
    let leads: &[&str] = if spent {
        &[
            " to vpa ",
            "info:",
            " at ",
            " to ",
            " towards ",
            "trf to ",
            " for ",
        ]
    } else {
        &[" from vpa ", " from ", " by ", "info:"]
    };
    for lead in leads {
        let Some(pos) = lower.find(lead) else {
            continue;
        };
        let start = pos + lead.len();
        let rest = &body[start..];
        let rest_lower = &lower[start..];
        let mut end = rest.len();
        for stop in [
            " on ", " ref", " upi", " avl", " via", " using", " dated", " has ", " is ", " and ",
            ". ", "(", ",", "\n", ";", " for ", " from ", " a/c",
        ] {
            if let Some(p) = rest_lower.find(stop) {
                end = end.min(p);
            }
        }
        let mut name = rest[..end].trim().trim_end_matches('.').trim().to_owned();
        if let Some(at) = name.find('@') {
            name.truncate(at);
        }
        let low = name.to_lowercase();
        let useless = name.chars().filter(char::is_ascii_alphabetic).count() < 2
            || [
                "your",
                "a/c",
                "ac ",
                "account",
                "card",
                "acct",
                "bank a",
                "xx",
                "self",
                "beneficiary",
            ]
            .iter()
            .any(|w| low.starts_with(w))
            || low
                .chars()
                .all(|c| c.is_ascii_digit() || c == 'x' || c == '*' || c == ' ');
        if useless {
            continue;
        }
        return name.chars().take(40).collect::<String>().trim().to_owned();
    }
    String::new()
}

/// A category for a payment, from the shop's name and the text.
fn category_for(merchant: &str, lower: &str) -> &'static str {
    let m = merchant.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w) || lower.contains(w));
    if lower.contains("atm") || lower.contains("cash withdrawal") || lower.contains("withdrawn") {
        "Cash"
    } else if has(&[
        "swiggy",
        "zomato",
        "restaurant",
        "cafe",
        "dominos",
        "pizza",
        "kfc",
        "mcdonald",
        "starbucks",
        "eatclub",
        "biryani",
        "bakery",
        "food",
    ]) {
        "Food"
    } else if has(&[
        "bigbasket",
        "blinkit",
        "zepto",
        "instamart",
        "dmart",
        "grofers",
        "jiomart",
        "more retail",
        "reliance fresh",
        "grocery",
        "supermarket",
        "kirana",
    ]) {
        "Groceries"
    } else if has(&[
        "uber",
        "ola",
        "rapido",
        "irctc",
        "makemytrip",
        "goibibo",
        "redbus",
        "indigo",
        "air india",
        "akasa",
        "metro",
        "fastag",
        "petrol",
        "fuel",
        "hpcl",
        "iocl",
        "bpcl",
        "indian oil",
        "shell",
    ]) {
        "Travel"
    } else if has(&[
        "amazon",
        "flipkart",
        "myntra",
        "ajio",
        "meesho",
        "nykaa",
        "tata cliq",
        "croma",
        "reliance digital",
        "decathlon",
        "ikea",
        "lenskart",
    ]) {
        "Shopping"
    } else if has(&[
        "airtel",
        "jio",
        "vodafone",
        "vi ",
        "bsnl",
        "electricity",
        "bescom",
        "tata power",
        "adani",
        "broadband",
        "recharge",
        "gas",
        "water bill",
        "act fibernet",
        "dth",
        "tata play",
    ]) {
        "Bills"
    } else if has(&[
        "netflix",
        "spotify",
        "hotstar",
        "prime video",
        "bookmyshow",
        "youtube",
        "zee5",
        "sonyliv",
        "pvr",
        "inox",
        "apple",
        "google play",
    ]) {
        "Fun and subscriptions"
    } else if has(&[
        "pharma",
        "apollo",
        "1mg",
        "netmeds",
        "hospital",
        "clinic",
        "medical",
        "diagnostic",
        "pharmeasy",
    ]) {
        "Health"
    } else if has(&["rent", "nobroker", "society", "maintenance"]) {
        "Home"
    } else if has(&[
        "insurance",
        "lic",
        "mutual fund",
        "sip",
        "zerodha",
        "groww",
        "emi",
        "loan",
    ]) {
        "Money and EMIs"
    } else if lower.contains("upi") && !merchant.is_empty() {
        "Transfers"
    } else {
        "Other"
    }
}

/// Read money from a bank, card or UPI text. None when the text doesn't
/// say that money moved.
pub(crate) fn parse_txn(body: &str) -> Option<Txn> {
    let lower = body.to_lowercase();
    if NOT_YET.iter().any(|w| lower.contains(w)) {
        return None;
    }
    let debit = first_of(&lower, DEBIT_WORDS);
    let credit = first_of(&lower, CREDIT_WORDS);
    let spent = match (debit, credit) {
        (Some(d), Some(c)) => d < c,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => return None,
    };
    let looks_banky = [
        "a/c", "acct", "account", "upi", "card", "imps", "neft", "rtgs", "bank", "wallet",
    ]
    .iter()
    .any(|w| lower.contains(w));
    if !looks_banky {
        return None;
    }
    let amount = amount_in(&lower)?;
    let merchant = merchant_in(body, &lower, spent);
    let category = if spent {
        category_for(&merchant, &lower)
    } else {
        "Money in"
    };
    Some(Txn {
        amount,
        spent,
        merchant,
        account: account_in(body),
        category,
    })
}

/// True when `from` looks like a person: a phone number or a contact name,
/// not a business sender id like "AX-HDFCBK".
fn from_a_person(from: &str) -> bool {
    let f = from.trim();
    let digits = f.chars().filter(char::is_ascii_digit).count();
    if f.starts_with('+')
        || (digits >= 10 && f.chars().all(|c| c.is_ascii_digit() || " -+()".contains(c)))
    {
        return true;
    }
    let sender_id = f.len() <= 14
        && f.contains('-')
        && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && f.chars().filter(char::is_ascii_lowercase).count() == 0;
    let short_code = digits == f.len() && digits <= 6;
    !sender_id && !short_code && f.chars().any(char::is_alphabetic) && f.contains(' ')
}

/// Which group a text goes in.
pub(crate) fn group_of(from: &str, body: &str) -> TextGroup {
    if let Some(t) = parse_txn(body) {
        return if t.spent {
            TextGroup::Spending
        } else {
            TextGroup::Income
        };
    }
    let lower = body.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if from_a_person(from) {
        return TextGroup::Personal;
    }
    let promo_sender = from.trim().to_uppercase().ends_with("-P");
    if !promo_sender
        && has(&[
            "bill",
            " due",
            "emi",
            "recharge",
            "statement",
            "pay by",
            "overdue",
            "premium",
            "autopay",
            "renew",
            "expires",
            "expiring",
            "validity",
        ])
    {
        return TextGroup::Bills;
    }
    if has(&[
        "deliver",
        "shipped",
        "dispatched",
        "out for",
        "parcel",
        "courier",
        "your order",
        "arriving",
        "picked up",
        "awb",
        "tracking",
    ]) {
        return TextGroup::Deliveries;
    }
    if promo_sender
        || has(&[
            "offer",
            "% off",
            "cashback",
            "discount",
            "sale",
            "coupon",
            "flat ",
            "upto",
            "up to",
            "hurry",
            "limited period",
            "pre-approved",
            "preapproved",
            "click",
            "http",
            "win ",
            "free ",
        ])
    {
        return TextGroup::Offers;
    }
    TextGroup::Other
}

pub(crate) fn rupees(paise: i64) -> String {
    let whole = paise / 100;
    let frac = paise % 100;
    // Indian grouping: 1,23,456.
    let digits = whole.to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, c) in digits.chars().enumerate() {
        out.push(c);
        let left = len - i - 1;
        if left > 0 && (left == 3 || (left > 3 && (left - 3).is_multiple_of(2))) {
            out.push(',');
        }
    }
    if frac > 0 {
        format!("₹{out}.{frac:02}")
    } else {
        format!("₹{out}")
    }
}

const SPEND_NOTE: &str = "Counts only money that a bank or UPI app told you about by text, or by \
                          mail when mail is connected; one payment told both ways counts once. Cash and \
                          payments nobody wrote about aren't here.";

/// Keep one payment, unless it is one already kept from another text or
/// mail: then only note where else it was told.
pub(crate) fn record_txn(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
    at: i64,
    m: &Txn,
    sender: &str,
) -> Result<(), RainError> {
    let kind = if m.spent { "spent" } else { "received" };
    let mut stmt = tx.prepare_cached(
        "SELECT key, at, merchant, account, also FROM txn
          WHERE amount = ?1 AND kind = ?2 AND at BETWEEN ?3 AND ?4",
    )?;
    let near = stmt
        .query_map(params![m.amount, kind, at - 900, at + 900], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let twin = near.into_iter().find(|(k, t, merchant, account, also)| {
        k == key
            || also.lines().any(|l| l == key)
            || crate::same::same_payment(
                (*t, m.amount, kind, merchant, account),
                (at, m.amount, kind, &m.merchant, &m.account),
            )
    });
    match twin {
        Some((k, _, _, _, also)) => {
            if k != key && !also.lines().any(|l| l == key) {
                tx.execute(
                    "UPDATE txn SET also = also || ?2 || char(10) WHERE key = ?1",
                    params![k, key],
                )?;
            }
        }
        None => {
            tx.execute(
                "INSERT OR IGNORE INTO txn (key, at, amount, kind, merchant, account, category, sender)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![key, at, m.amount, kind, m.merchant, m.account, m.category, sender],
            )?;
        }
    }
    Ok(())
}

impl RainCore {
    /// Read new texts and keep the money they mention. Returns false when
    /// reading texts is off.
    pub(crate) fn sync_texts(&self, host: &dyn ToolHost) -> Result<bool, RainError> {
        let at = now();
        let since = self
            .setting("texts.synced_at".into())?
            .and_then(|s| s.parse::<i64>().ok())
            .map(|s| s - 600)
            .unwrap_or(at - 92 * 86_400);
        let Some(texts) = safe_texts(host, since, 5000) else {
            return Ok(false);
        };
        {
            let mut db = self.db();
            let tx = db.transaction()?;
            for t in &texts {
                let Some(m) = parse_txn(&t.body) else {
                    continue;
                };
                record_txn(&tx, &format!("sms:{}", t.id), t.at, &m, &t.from)?;
            }
            tx.commit()?;
        }
        self.set_setting("texts.synced_at".into(), at.to_string())?;
        Ok(true)
    }

    /// Keep the payments that bank and UPI mail tell of, beside those from texts.
    pub(crate) fn payments_from_mail(&self, mail: &[apps::Mail]) -> Result<(), RainError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for m in mail.iter().filter(|m| !m.key.starts_with("sms:")) {
            let body = format!("{}\n{}", m.subject, m.preview);
            if has_one_time_code(&body) {
                continue;
            }
            if let Some(t) = parse_txn(&body) {
                record_txn(&tx, &m.key, m.at, &t, &m.from)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn period_range(&self, period: SpendPeriod) -> (i64, i64, &'static str) {
        let clock = self.clock();
        let at = now();
        let today = clock.day(at);
        let start_of = |day: &str| clock.day_start(day).unwrap_or(at);
        let month_start = format!("{}-01", &today[..7]);
        match period {
            SpendPeriod::Today => (start_of(&today), at + 1, "Today"),
            SpendPeriod::Week => (start_of(&today) - 6 * 86_400, at + 1, "The last 7 days"),
            SpendPeriod::Month => (start_of(&month_start), at + 1, "This month"),
            SpendPeriod::LastMonth => {
                let y: i32 = today[..4].parse().unwrap_or(2026);
                let m: u32 = today[5..7].parse().unwrap_or(1);
                let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
                (
                    start_of(&format!("{py:04}-{pm:02}-01")),
                    start_of(&month_start),
                    "Last month",
                )
            }
        }
    }
}

#[uniffi::export]
impl RainCore {
    /// Spending and money in for `period`, from bank and UPI texts.
    pub fn spend_summary(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        period: SpendPeriod,
    ) -> Result<SpendSummary, RainError> {
        let on = self.sync_texts(tools.as_ref())?;
        let (from, to, label) = self.period_range(period);
        let db = self.db();
        let total = |kind: &str| -> Result<(i64, u32), RainError> {
            Ok(db.query_row(
                "SELECT coalesce(sum(amount), 0), count(*) FROM txn
                 WHERE kind = ?1 AND at >= ?2 AND at < ?3",
                params![kind, from, to],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        };
        let (spent, count) = total("spent")?;
        let (received, _) = total("received")?;
        let lines = |column: &str, limit: u32| -> Result<Vec<SpendLine>, RainError> {
            let mut stmt = db.prepare(&format!(
                "SELECT CASE WHEN {column} = '' THEN 'Not named' ELSE {column} END AS name,
                        sum(amount), count(*)
                 FROM txn WHERE kind = 'spent' AND at >= ?1 AND at < ?2
                 GROUP BY lower(name) ORDER BY sum(amount) DESC LIMIT ?3"
            ))?;
            let rows = stmt.query_map(params![from, to, limit], |r| {
                Ok(SpendLine {
                    name: r.get(0)?,
                    amount: r.get(1)?,
                    count: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        Ok(SpendSummary {
            period,
            label: label.into(),
            spent,
            received,
            count,
            by_category: lines("category", 20)?,
            by_merchant: lines("merchant", 8)?,
            note: if on {
                SPEND_NOTE.into()
            } else {
                "Turn on reading texts in Connections to see your spending.".into()
            },
        })
    }

    /// The phone's texts from the last `days` days, sorted into groups,
    /// newest first, at most 40 a group. Codes are left out.
    pub fn texts_overview(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        days: u32,
    ) -> Result<TextsOverview, RainError> {
        let host = tools.as_ref();
        if !host.can_read_texts() {
            return Ok(TextsOverview {
                on: false,
                groups: Vec::new(),
                hidden_codes: 0,
            });
        }
        let since = now() - i64::from(days.clamp(1, 92)) * 86_400;
        let raw = host.text_messages(since, 3000);
        let hidden_codes = raw.iter().filter(|t| has_one_time_code(&t.body)).count() as u32;
        let texts = safe_texts(host, since, 3000).unwrap_or_default();
        self.sync_texts(host)?;
        let mut groups: Vec<TextGroupList> = TextGroup::all()
            .into_iter()
            .map(|g| TextGroupList {
                group: g,
                title: g.title().into(),
                count: 0,
                items: Vec::new(),
            })
            .collect();
        for t in texts {
            let group = group_of(&t.from, &t.body);
            let txn = parse_txn(&t.body);
            let slot = groups
                .iter_mut()
                .find(|g| g.group == group)
                .expect("every group");
            slot.count += 1;
            if slot.items.len() < 40 {
                slot.items.push(TextItem {
                    id: t.id,
                    from: t.from,
                    body: t.body,
                    at: t.at,
                    amount: txn.as_ref().map(|m| m.amount),
                    merchant: txn
                        .as_ref()
                        .map(|m| m.merchant.clone())
                        .filter(|m| !m.is_empty()),
                    category: txn.map(|m| m.category.to_owned()),
                });
            }
        }
        groups.retain(|g| g.count > 0);
        Ok(TextsOverview {
            on: true,
            groups,
            hidden_codes,
        })
    }
}

impl RainCore {
    /// The `spend_summary` tool's answer.
    pub(crate) fn spend_for_model(
        &self,
        host: &dyn ToolHost,
        period: &str,
    ) -> Result<String, String> {
        if !host.can_read_texts() {
            return Err("Reading texts is off. The person can turn it on in Connections.".into());
        }
        self.sync_texts(host).map_err(|e| e.to_string())?;
        let period = match period
            .trim()
            .to_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "today" => SpendPeriod::Today,
            "week" | "this_week" | "last_7_days" => SpendPeriod::Week,
            "last_month" => SpendPeriod::LastMonth,
            _ => SpendPeriod::Month,
        };
        let (from, to, label) = self.period_range(period);
        let clock = self.clock();
        let db = self.db();
        let mut stmt = db
            .prepare(
                "SELECT at, amount, kind, merchant, category, account FROM txn
                 WHERE at >= ?1 AND at < ?2 ORDER BY at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows: Vec<(i64, i64, String, String, String, String)> = stmt
            .query_map(params![from, to], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .and_then(|rows| rows.collect())
            .map_err(|e| e.to_string())?;
        if rows.is_empty() {
            return Ok(format!(
                "{label}: no bank or UPI texts about money. {SPEND_NOTE}"
            ));
        }
        let spent: i64 = rows.iter().filter(|r| r.2 == "spent").map(|r| r.1).sum();
        let received: i64 = rows.iter().filter(|r| r.2 == "received").map(|r| r.1).sum();
        let mut by_cat: Vec<(String, i64, u32)> = Vec::new();
        for r in rows.iter().filter(|r| r.2 == "spent") {
            match by_cat.iter_mut().find(|c| c.0 == r.4) {
                Some(c) => {
                    c.1 += r.1;
                    c.2 += 1;
                }
                None => by_cat.push((r.4.clone(), r.1, 1)),
            }
        }
        by_cat.sort_by_key(|c| std::cmp::Reverse(c.1));
        let mut out = format!(
            "{label} ({} to {}): spent {} in {} payments, received {}.\nBy category:\n",
            clock.day(from),
            clock.day(to - 1),
            rupees(spent),
            rows.iter().filter(|r| r.2 == "spent").count(),
            rupees(received)
        );
        for (name, amount, n) in &by_cat {
            out.push_str(&format!("- {name}: {} ({n})\n", rupees(*amount)));
        }
        out.push_str("Payments, newest first:\n");
        for r in rows.iter().take(60) {
            let who = if r.3.is_empty() {
                "not named"
            } else {
                r.3.as_str()
            };
            let acct = if r.5.is_empty() {
                String::new()
            } else {
                format!(", account ending {}", r.5)
            };
            out.push_str(&format!(
                "- {} · {} {} · {who} · {}{acct}\n",
                clock.local(r.0),
                if r.2 == "spent" { "spent" } else { "received" },
                rupees(r.1),
                r.4
            ));
        }
        out.push_str(SPEND_NOTE);
        Ok(out)
    }
}

/// The money tool, offered only when reading texts is on.
pub(crate) fn spend_tool() -> rain_llm::Tool {
    assist::tool(
        assist::SPEND_SUMMARY,
        "Sum up the person's spending and money in, read from bank, card and UPI text \
         messages on their phone: totals, categories and each payment. Use it for questions \
         like \"my spend summary\" or \"how much did I spend on food this month\". It only \
         sees money that sent a text.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "period": { "type": "string", "enum": ["today", "week", "month", "last_month"], "description": "month if left out" }
            }
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_spotted() {
        assert!(has_one_time_code(
            "483920 is your OTP for login. Do not share."
        ));
        assert!(has_one_time_code("Your verification code: 1234"));
        assert!(has_one_time_code("Use 99881234 as your one-time password"));
        assert!(!has_one_time_code(
            "Your electricity bill of Rs 1240 is due on 20 Dec."
        ));
        assert!(!has_one_time_code("Your parcel is out for delivery today."));
        assert!(!has_one_time_code("OTP not needed for this one"));
    }

    #[test]
    fn bank_and_upi_texts_become_payments() {
        let t = parse_txn("Rs.250.00 debited from A/c XX1234 on 14-12-26 to VPA swiggy@icici (UPI Ref No 4321). Avl Bal Rs 5,000.00").expect("a payment");
        assert_eq!(t.amount, 25_000);
        assert!(t.spent);
        assert_eq!(t.merchant, "swiggy");
        assert_eq!(t.account, "1234");
        assert_eq!(t.category, "Food");

        let t = parse_txn("INR 1,299.00 spent on HDFC Bank Card x5678 at AMAZON PAY INDIA on 2026-12-14. Avl Lmt: INR 50,000").expect("a payment");
        assert_eq!(t.amount, 129_900);
        assert_eq!(t.merchant, "AMAZON PAY INDIA");
        assert_eq!(t.account, "5678");
        assert_eq!(t.category, "Shopping");

        let t = parse_txn("Your a/c no. XXXXXXXX9012 is credited with Rs 50000.00 on 01-12-26 by NEFT from ACME PVT LTD.").expect("a payment");
        assert!(!t.spent);
        assert_eq!(t.amount, 5_000_000);
        assert_eq!(t.account, "9012");

        let t = parse_txn(
            "Your a/c XX1111 is debited for Rs.120 and credited to a/c of Ravi Kumar via UPI",
        )
        .expect("a payment");
        assert!(t.spent);
        assert_eq!(t.amount, 12_000);

        assert!(parse_txn("Your electricity bill of Rs 1240 is due on 20 Dec.").is_none());
        assert!(parse_txn("Rs 500 will be debited from your a/c for autopay").is_none());
        assert!(parse_txn("Flat 50% off, shop now!").is_none());
    }

    #[test]
    fn texts_land_in_groups() {
        assert_eq!(
            group_of("AX-HDFCBK", "Rs.250.00 debited from A/c XX1234 via UPI"),
            TextGroup::Spending
        );
        assert_eq!(
            group_of("JD-SBIINB", "Your a/c XX12 credited with Rs 100 by UPI"),
            TextGroup::Income
        );
        assert_eq!(
            group_of("VM-AIRTEL", "Your Airtel bill of Rs 499 is due on 20 Dec"),
            TextGroup::Bills
        );
        assert_eq!(
            group_of("BZ-AMAZON", "Your order is out for delivery today"),
            TextGroup::Deliveries
        );
        assert_eq!(
            group_of("VK-MYNTRA-P", "Flat 60% off this weekend"),
            TextGroup::Offers
        );
        assert_eq!(
            group_of("+919876543210", "Reached home?"),
            TextGroup::Personal
        );
        assert_eq!(group_of("Amma", "Call me"), TextGroup::Other);
        assert_eq!(group_of("Asha Rao", "Call me"), TextGroup::Personal);
    }

    #[test]
    fn one_payment_told_by_text_and_mail_counts_once() {
        let dir = std::env::temp_dir().join(format!("rain-txn-{}", ulid::Ulid::generate()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("rain.db");
        let mut db = crate::db::open(path.to_str().expect("utf-8")).expect("open");
        let tx = db.transaction().expect("tx");
        let sms = parse_txn("Rs.250.00 debited from A/c XX1234 to VPA swiggy@icici (UPI Ref 1).")
            .expect("sms");
        let mail = parse_txn("Alert: Rs 250.00 debited from account XX1234 at SWIGGY via UPI")
            .expect("mail");
        let other = parse_txn("Rs.250.00 debited from A/c XX1234 to VPA zomato@icici (UPI Ref 2).")
            .expect("other");
        record_txn(&tx, "sms:1", 1_000, &sms, "AX-HDFCBK").expect("sms");
        record_txn(&tx, "gmail:a", 1_200, &mail, "alerts@hdfcbank.net").expect("mail");
        // The same mail again (Outlook too, or a second read) changes nothing.
        record_txn(&tx, "gmail:a", 1_200, &mail, "alerts@hdfcbank.net").expect("again");
        record_txn(&tx, "sms:2", 1_100, &other, "AX-HDFCBK").expect("other");
        let kept: Vec<(String, String)> = {
            let mut stmt = tx
                .prepare("SELECT key, also FROM txn ORDER BY key")
                .expect("select");
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .expect("rows")
                .collect::<Result<_, _>>()
                .expect("rows")
        };
        assert_eq!(
            kept,
            [
                ("sms:1".to_owned(), "gmail:a\n".to_owned()),
                ("sms:2".to_owned(), String::new())
            ]
        );
    }

    #[test]
    fn rupees_use_indian_grouping() {
        assert_eq!(rupees(12_345_600), "₹1,23,456");
        assert_eq!(rupees(25_050), "₹250.50");
        assert_eq!(rupees(99_900), "₹999");
    }
}
