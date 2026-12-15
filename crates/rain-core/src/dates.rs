//! Finding dates and clock times written in texts and mail, the way Indian
//! banks, shops, airlines and the railways write them: "20/12/2026",
//! "20-12-26", "20-Dec-26", "20 Dec", "Dec 20, 2026", "20th December",
//! "2026-12-20". Plain rules, no model, same answer every time.

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// A calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Ymd {
    pub y: i64,
    pub m: u32,
    pub d: u32,
}

impl Ymd {
    pub fn day(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }

    fn valid(self) -> bool {
        (1..=12).contains(&self.m) && self.d >= 1 && self.d <= days_in(self.y, self.m)
    }
}

fn days_in(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

fn month_word(word: &str) -> Option<u32> {
    let w = word.to_lowercase();
    if w.len() < 3 {
        return None;
    }
    let head = &w[..3];
    let at = MONTHS.iter().position(|m| *m == head)?;
    // "march" and "mar" yes, "marketing" no.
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
    ][at];
    let ok = w.len() == 3 || full.starts_with(&w) || (w.len() == 4 && w == "sept");
    ok.then_some(at as u32 + 1)
}

fn year(text: &str) -> Option<i64> {
    let y: i64 = text.parse().ok()?;
    match text.len() {
        2 => Some(2000 + y),
        4 if (2000..2100).contains(&y) => Some(y),
        _ => None,
    }
}

/// A day number like "20", "20th", "1st", "02".
fn day_number(text: &str) -> Option<u32> {
    let t = text
        .trim_end_matches("st")
        .trim_end_matches("nd")
        .trim_end_matches("rd")
        .trim_end_matches("th");
    if t.is_empty() || t.len() > 2 || !t.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let d: u32 = t.parse().ok()?;
    (1..=31).contains(&d).then_some(d)
}

/// Splits text into words, keeping digits, letters and the separators
/// that belong inside a date ("20/12/26", "20-dec-26").
fn tokens(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        let keep = c.is_alphanumeric() || matches!(c, '/' | '-' | '.');
        match (keep, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, text[s..i].trim_end_matches(['.', '-']).to_owned()));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, text[s..].trim_end_matches(['.', '-']).to_owned()));
    }
    out
}

/// A day written in one token: "20/12/2026", "20-12-26", "2026-12-20",
/// "20-dec-26", "20dec", "20.12.2026".
fn one_token(token: &str, today: Ymd) -> Option<Ymd> {
    let t = token.to_lowercase();
    let parts: Vec<&str> = t.split(['/', '-', '.']).filter(|p| !p.is_empty()).collect();
    let found = match parts.as_slice() {
        [y, m, d] if y.len() == 4 => Ymd {
            y: year(y)?,
            m: m.parse().ok()?,
            d: d.parse().ok()?,
        },
        [d, m, y] => {
            let m = m.parse().ok().or_else(|| month_word(m))?;
            Ymd {
                y: year(y)?,
                m,
                d: day_number(d)?,
            }
        }
        [d, m] => {
            // "20/12" or "20-dec": no year, the next one that fits.
            let m = m.parse().ok().or_else(|| month_word(m))?;
            return next_with(day_number(d)?, m, today);
        }
        [single] => {
            // "20dec", "20dec2026"
            let digits: String = single.chars().take_while(char::is_ascii_digit).collect();
            let rest = &single[digits.len()..];
            let letters: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
            let tail = &rest[letters.len()..];
            if digits.is_empty() || letters.is_empty() {
                return None;
            }
            let d = day_number(&digits)?;
            let m = month_word(&letters)?;
            if tail.is_empty() {
                return next_with(d, m, today);
            }
            Ymd {
                y: year(tail)?,
                m,
                d,
            }
        }
        _ => return None,
    };
    found.valid().then_some(found)
}

/// The day `d` of month `m` closest ahead of `today`, allowing a week back
/// (a text sent after its date still names that recent day).
fn next_with(d: u32, m: u32, today: Ymd) -> Option<Ymd> {
    for y in [today.y, today.y + 1] {
        let c = Ymd { y, m, d };
        if c.valid() && ordinal(c) >= ordinal(today) - 7 {
            return Some(c);
        }
    }
    None
}

/// Days since 1970 for a day.
pub(crate) fn ordinal(day: Ymd) -> i64 {
    let y = if day.m <= 2 { day.y - 1 } else { day.y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(day.m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day.d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Reads "YYYY-MM-DD".
pub(crate) fn parse_day(text: &str) -> Option<Ymd> {
    let mut p = text.trim().split('-');
    let day = Ymd {
        y: p.next()?.parse().ok()?,
        m: p.next()?.parse().ok()?,
        d: p.next()?.parse().ok()?,
    };
    day.valid().then_some(day)
}

/// Every date in `text`, in order, with the byte offset where it starts.
/// `today` settles dates written without a year.
pub(crate) fn dates_in(text: &str, today: Ymd) -> Vec<(usize, Ymd)> {
    let toks = tokens(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let (at, t) = (&toks[i].0, toks[i].1.as_str());
        if let Some(day) = one_token(t, today) {
            out.push((*at, day));
            i += 1;
            continue;
        }
        let next = |k: usize| toks.get(i + k).map(|x| x.1.as_str());
        // "20 Dec 2026", "20th December", "20 Dec"
        if let (Some(d), Some(m)) = (day_number(t), next(1).and_then(month_word)) {
            match next(2).and_then(year) {
                Some(y) => {
                    let day = Ymd { y, m, d };
                    if day.valid() {
                        out.push((*at, day));
                    }
                    i += 3;
                }
                None => {
                    if let Some(day) = next_with(d, m, today) {
                        out.push((*at, day));
                    }
                    i += 2;
                }
            }
            continue;
        }
        // "Dec 20, 2026", "December 20"
        if let (Some(m), Some(d)) = (month_word(t), next(1).and_then(day_number)) {
            match next(2).and_then(year) {
                Some(y) => {
                    let day = Ymd { y, m, d };
                    if day.valid() {
                        out.push((*at, day));
                    }
                    i += 3;
                }
                None => {
                    if let Some(day) = next_with(d, m, today) {
                        out.push((*at, day));
                    }
                    i += 2;
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Every clock time in `text`: "17:35", "06.00", "5:30 pm", "0815 hrs".
/// Returns (offset, minutes after midnight).
pub(crate) fn times_in(text: &str) -> Vec<(usize, u32)> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // "08:15-09:30" is two times; "24-12-26" and "DEP:17:35" are not.
        let range = i >= 6 && bytes[i - 1] == b'-' && bytes[i - 4] == b':' && {
            let w = &bytes[i - 6..i - 1];
            w[0].is_ascii_digit()
                && w[1].is_ascii_digit()
                && w[3].is_ascii_digit()
                && w[4].is_ascii_digit()
        };
        let joined = i > 0
            && !range
            && (matches!(bytes[i - 1], b'0'..=b'9' | b'/' | b'.')
                || (matches!(bytes[i - 1], b':' | b'-') && i > 1 && bytes[i - 2].is_ascii_digit()));
        if !bytes[i].is_ascii_digit() || joined {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        let first = &lower[i..j];
        let mut found = None;
        if (1..=2).contains(&first.len())
            && j + 2 < bytes.len()
            && (bytes[j] == b':' || bytes[j] == b'.')
            && bytes[j + 1].is_ascii_digit()
            && bytes[j + 2].is_ascii_digit()
            && !bytes.get(j + 3).is_some_and(|b| {
                b.is_ascii_digit()
                    || *b == b'/'
                    || (*b == b'.' && bytes.get(j + 4).is_some_and(u8::is_ascii_digit))
            })
        {
            let h: u32 = first.parse().unwrap_or(99);
            let m: u32 = lower[j + 1..j + 3].parse().unwrap_or(99);
            let rest = lower[j + 3..].trim_start();
            let h = if rest.starts_with("pm") && h < 12 {
                h + 12
            } else if rest.starts_with("am") && h == 12 {
                0
            } else {
                h
            };
            if h < 24 && m < 60 {
                found = Some(h * 60 + m);
            }
            j += 3;
        } else if first.len() == 4 && lower[j..].trim_start().starts_with("hrs") {
            let h: u32 = first[..2].parse().unwrap_or(99);
            let m: u32 = first[2..].parse().unwrap_or(99);
            if h < 24 && m < 60 {
                found = Some(h * 60 + m);
            }
        }
        if let Some(t) = found {
            out.push((i, t));
        }
        i = j.max(i + 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Ymd = Ymd {
        y: 2026,
        m: 12,
        d: 15,
    };

    fn first(text: &str) -> Option<String> {
        dates_in(text, TODAY).first().map(|(_, d)| d.day())
    }

    #[test]
    fn dates_in_many_shapes() {
        assert_eq!(first("due on 20/12/2026").as_deref(), Some("2026-12-20"));
        assert_eq!(first("DOJ:24-12-26,SL").as_deref(), Some("2026-12-24"));
        assert_eq!(first("by 05-Jan-27.").as_deref(), Some("2027-01-05"));
        assert_eq!(
            first("renews on 20 December").as_deref(),
            Some("2026-12-20")
        );
        assert_eq!(first("on Dec 3, 2027 at").as_deref(), Some("2027-12-03"));
        assert_eq!(first("valid till 2nd Jan").as_deref(), Some("2027-01-02"));
        assert_eq!(first("20Dec HYD-BLR").as_deref(), Some("2026-12-20"));
        assert_eq!(first("2026-12-31").as_deref(), Some("2026-12-31"));
        assert_eq!(first("Bal Rs 1,234.50 ref 998877"), None);
        assert_eq!(first("marketing may march"), None);
        // A day a week back stays this year; older rolls to next year.
        assert_eq!(first("on 10/12").as_deref(), Some("2026-12-10"));
        assert_eq!(first("on 01/12").as_deref(), Some("2027-12-01"));
    }

    #[test]
    fn times_in_many_shapes() {
        let t = |s: &str| times_in(s).first().map(|x| x.1);
        assert_eq!(t("DEP:17:35,"), Some(17 * 60 + 35));
        assert_eq!(t("at 5:30 pm"), Some(17 * 60 + 30));
        assert_eq!(t("dep 0815 hrs"), Some(8 * 60 + 15));
        assert_eq!(t("on 20.12.2026"), None);
        assert_eq!(t("Rs 1,234.50"), None);
        let both: Vec<u32> = times_in("20Dec 08:15-09:30.")
            .into_iter()
            .map(|x| x.1)
            .collect();
        assert_eq!(both, vec![8 * 60 + 15, 9 * 60 + 30]);
    }
}
