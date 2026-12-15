//! One-time sign-in codes for sign-ins that start in RAIN's own browser.
//!
//! The rules, all checked here so both phones follow the same ones:
//! - Only a code from the same service: mail from the site's own domain, or a
//!   text whose sender id or words name the site's brand.
//! - Only within about five minutes of the sign-in RAIN saw start.
//! - Never a bank, UPI, card or payment code, and never on such a site.
//! - Nothing is stored: the code goes back to the browser and nowhere else,
//!   never to a model, a task, the brief or memory.

use crate::{RainCore, TextMessage, ToolHost, now};

/// A code found for a sign-in, and who sent it, for the browser to fill and show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInCode {
    pub code: String,
    /// Who sent it, as the person would know them: "AX-AMAZON" or "Amazon".
    pub from: String,
    /// "text" or "mail".
    pub via: String,
}

/// How long after a sign-in starts a code still counts, in seconds.
const WINDOW: i64 = 5 * 60;

/// Words that mark a message about money moving. Such a code is never used.
const MONEY_WORDS: &[&str] = &[
    "bank",
    "upi",
    "txn",
    "transaction",
    "payment",
    "paying",
    "pay ",
    "debit",
    "credit card",
    "card ending",
    "card no",
    "a/c",
    "acct",
    "account no",
    " rs.",
    " rs ",
    " inr",
    "₹",
    "netbanking",
    "net banking",
    "mpin",
    "beneficiary",
    "transfer",
    "amount",
    "purchase",
    "authorise",
    "authorize",
    "3d secure",
    "3ds",
    " emi ",
    "wallet",
    "refund",
];

/// Sites where no code is ever filled: banks, cards, payments, wallets, trading.
const MONEY_SITES: &[&str] = &[
    "bank",
    "pay",
    "upi",
    "sbi",
    "hdfc",
    "icici",
    "axis",
    "kotak",
    "idfc",
    "indusind",
    "pnb",
    "canara",
    "unionbank",
    "bankofbaroda",
    "rbl",
    "federal",
    "yesbank",
    "aubank",
    "amex",
    "americanexpress",
    "citi",
    "hsbc",
    "sc.com",
    "barclays",
    "razorpay",
    "paypal",
    "stripe",
    "phonepe",
    "paytm",
    "mobikwik",
    "cred",
    "bhim",
    "npci",
    "zerodha",
    "groww",
    "upstox",
    "angelone",
    "coinbase",
    "binance",
    "wazirx",
    "coindcx",
    "bajajfinserv",
    "card",
    "wise.com",
    "revolut",
    "visa",
    "mastercard",
    "rupay",
    "loan",
    "finance",
    "insurance",
    "licindia",
    "policybazaar",
];

/// The public suffixes common enough to strip when finding a site's name.
const SUFFIXES: &[&str] = &[
    "co.in", "net.in", "org.in", "gov.in", "co.uk", "org.uk", "com.au", "co.jp", "com", "in",
    "org", "net", "io", "app", "co", "ai", "dev", "me", "uk", "us", "info", "biz", "shop", "store",
];

/// "amazon.in" for "www.amazon.in" or "accounts.amazon.in".
pub(crate) fn registrable(host: &str) -> String {
    let host = host.trim().trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
    for suffix in SUFFIXES {
        if let Some(rest) = host.strip_suffix(&format!(".{suffix}")) {
            let name = rest.rsplit('.').next().unwrap_or(rest);
            return format!("{name}.{suffix}");
        }
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        parts[parts.len() - 2..].join(".")
    } else {
        host
    }
}

/// "amazon" for "accounts.amazon.in": the site's name without its suffix.
pub(crate) fn brand(host: &str) -> String {
    let reg = registrable(host);
    reg.split('.').next().unwrap_or("").to_owned()
}

/// True for a bank, card, payment, wallet or trading site.
pub(crate) fn money_site(host: &str) -> bool {
    let reg = registrable(host);
    MONEY_SITES.iter().any(|w| reg.contains(w))
}

/// True when the words are about money moving.
fn about_money(text: &str) -> bool {
    let lower = text.to_lowercase();
    MONEY_WORDS.iter().any(|w| lower.contains(w))
}

/// The code in a message: a run of 4 to 8 digits, the one nearest after a code word.
pub(crate) fn code_in(text: &str) -> Option<String> {
    if !crate::texts::has_one_time_code(text) {
        return None;
    }
    let lower = text.to_lowercase();
    let mut runs: Vec<(usize, String)> = Vec::new();
    let mut start = 0usize;
    let mut run = String::new();
    for (i, c) in lower
        .char_indices()
        .chain(std::iter::once((lower.len(), ' ')))
    {
        if c.is_ascii_digit() {
            if run.is_empty() {
                start = i;
            }
            run.push(c);
        } else {
            if (4..=8).contains(&run.len()) {
                // A number glued to letters or a decimal point is not a code.
                let before = lower[..start].chars().next_back();
                let glued = matches!(before, Some(b) if b.is_ascii_alphanumeric() || b == '.' || b == ',')
                    || c.is_ascii_alphabetic()
                    || c == '.'
                        && lower[i + 1..]
                            .chars()
                            .next()
                            .is_some_and(|n| n.is_ascii_digit());
                if !glued {
                    runs.push((start, std::mem::take(&mut run)));
                }
            }
            run.clear();
        }
    }
    let marks = ["otp", "code", "passcode", "verification"];
    let mark = marks.iter().filter_map(|m| lower.find(m)).min();
    match mark {
        Some(at) => runs
            .iter()
            .find(|(i, _)| *i > at)
            .or_else(|| runs.last())
            .map(|(_, r)| r.clone()),
        None => runs.first().map(|(_, r)| r.clone()),
    }
}

/// A sender id or name that is the site's own: "AX-AMAZON" for amazon.in.
/// Indian sender ids are six letters, so "AMAZON" or the brand's first six.
fn sender_is(from: &str, brand: &str) -> bool {
    if brand.len() < 3 {
        return false;
    }
    let id: String = from
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    // A phone number is a person, not a service.
    if id.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let six: String = brand.chars().take(6).collect();
    id.contains(brand) || (six.len() >= 5 && id.contains(&six))
}

/// True when the message's own words name the site.
fn names(text: &str, brand: &str) -> bool {
    brand.len() >= 3 && text.to_lowercase().contains(brand)
}

/// The code in one text, when it is the site's own and about signing in.
/// `from` is empty when the phone didn't say who sent it; the words must then
/// name the site.
#[uniffi::export]
pub fn sign_in_code_in_text(site: String, from: String, body: String) -> Option<SignInCode> {
    if money_site(&site) || about_money(&body) {
        return None;
    }
    let brand = brand(&site);
    // A sender id with letters is a service; a bare number is a person.
    let service = from.chars().any(|c| c.is_ascii_alphabetic());
    let theirs = if from.trim().is_empty() {
        names(&body, &brand)
    } else {
        sender_is(&from, &brand) || (service && names(&body, &brand))
    };
    if !theirs {
        return None;
    }
    let code = code_in(&body)?;
    Some(SignInCode {
        code,
        from: if from.trim().is_empty() { brand } else { from },
        via: "text".into(),
    })
}

/// The site's own mail domain: "amazon.in" mail for amazon.in, or the same
/// name under another suffix ("amazon.com"), but never a look-alike.
fn mail_is(address: &str, site: &str) -> bool {
    let Some(domain) = address.rsplit('@').next().filter(|_| address.contains('@')) else {
        return false;
    };
    let theirs = registrable(domain);
    let ours = registrable(site);
    theirs == ours || (brand(domain) == brand(site) && brand(site).len() >= 4)
}

#[uniffi::export]
impl RainCore {
    /// A sign-in code for `site`, sent at or after `since` (unix seconds) and
    /// within five minutes of it, from the site's own sender: texts when the
    /// person lets RAIN read them, then linked mail. None when there is none
    /// yet, when the window has passed, or when the site or the message is
    /// about money. Nothing here is stored.
    pub fn sign_in_code(
        &self,
        tools: std::sync::Arc<dyn ToolHost>,
        site: String,
        since: i64,
    ) -> Option<SignInCode> {
        let host = tools.as_ref();
        if money_site(&site) || now() > since + WINDOW + 60 {
            return None;
        }
        let from = since - 30;
        let until = since + WINDOW;
        if host.can_read_texts() {
            let texts: Vec<TextMessage> = host.text_messages(from, 20);
            for t in texts.into_iter().filter(|t| t.at >= from && t.at <= until) {
                if let Some(found) =
                    sign_in_code_in_text(site.clone(), t.from.clone(), t.body.clone())
                {
                    return Some(found);
                }
            }
        }
        let brand = brand(&site);
        for kind in self.linked_apps().unwrap_or_default() {
            let Ok(mail) = self.app_mail(kind, host, Some(&brand), from, 8) else {
                continue;
            };
            for m in mail.into_iter().filter(|m| m.at >= from && m.at <= until) {
                let words = format!("{} {}", m.subject, m.preview);
                if !mail_is(&m.address, &site) || about_money(&words) {
                    continue;
                }
                if let Some(code) = code_in(&words) {
                    return Some(SignInCode {
                        code,
                        from: m.from,
                        via: "mail".into(),
                    });
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sites_name() {
        assert_eq!(registrable("accounts.amazon.in"), "amazon.in");
        assert_eq!(registrable("www.swiggy.com"), "swiggy.com");
        assert_eq!(registrable("login.irctc.co.in"), "irctc.co.in");
        assert_eq!(brand("www.irctc.co.in"), "irctc");
    }

    #[test]
    fn reads_a_code() {
        assert_eq!(
            code_in("123456 is your Amazon OTP. Do not share it."),
            Some("123456".into())
        );
        assert_eq!(
            code_in("Your Swiggy verification code is 4821."),
            Some("4821".into())
        );
        assert_eq!(code_in("Hello, see you at 1030"), None);
    }

    #[test]
    fn only_the_sites_own_sender() {
        let body = "123456 is your Amazon OTP. Do not share it.".to_string();
        assert!(
            sign_in_code_in_text("amazon.in".into(), "AX-AMAZON".into(), body.clone()).is_some()
        );
        assert!(
            sign_in_code_in_text("swiggy.com".into(), "AX-AMAZON".into(), body.clone()).is_none()
        );
        assert!(
            sign_in_code_in_text("amazon.in".into(), "+919876543210".into(), body.clone())
                .is_none()
        );
        assert!(sign_in_code_in_text("amazon.in".into(), String::new(), body).is_some());
    }

    #[test]
    fn never_money() {
        let pay = "OTP 482913 for txn of Rs 2,000 at AMAZON on card ending 1234. Do not share."
            .to_string();
        assert!(sign_in_code_in_text("amazon.in".into(), "AX-AMAZON".into(), pay).is_none());
        let bank = "Your HDFC Bank login OTP is 556677.".to_string();
        assert!(sign_in_code_in_text("hdfcbank.com".into(), "AX-HDFCBK".into(), bank).is_none());
    }

    #[test]
    fn mail_from_the_same_domain() {
        assert!(mail_is("no-reply@amazon.in", "www.amazon.in"));
        assert!(mail_is("account-update@amazon.com", "amazon.in"));
        assert!(!mail_is("support@amaz0n-login.com", "amazon.in"));
        assert!(!mail_is("", "amazon.in"));
    }
}
