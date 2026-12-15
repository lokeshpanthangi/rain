//! Telling when two things are the same thing, arriving from different
//! places: a bank debit by text and by mail, a mail seen in Gmail and
//! Outlook, a meeting in two calendars, a reminder RAIN made beside the
//! calendar event it was made for.
//!
//! Everything here is plain rules on words, times and amounts, so it is
//! fast, offline and gives the same answer every time.

use std::collections::BTreeSet;

use crate::apps::Mail;

/// Words that say little about what a thing is.
const FILLER: &[&str] = &[
    "a", "an", "the", "to", "for", "of", "on", "at", "in", "and", "or", "with", "about", "from",
    "is", "are", "be", "my", "your", "our", "me", "you", "re", "fw", "fwd", "please", "pls",
    "reminder", "remind", "today", "tomorrow", "call", "meeting", "meet",
];

/// The words of a title that carry its meaning, lowercased.
pub(crate) fn words(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !FILLER.contains(w))
        // Plurals and simple endings: "bills" and "bill" are one word here.
        .map(|w| {
            if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
                w[..w.len() - 1].to_owned()
            } else {
                w.to_owned()
            }
        })
        .collect()
}

/// A title with "Re:", "Fwd:" and spacing taken off, for comparing.
fn plain(text: &str) -> String {
    let mut t = text.trim().to_lowercase();
    loop {
        let before = t.len();
        for p in ["re:", "fwd:", "fw:", "re :", "fwd :"] {
            if let Some(rest) = t.strip_prefix(p) {
                t = rest.trim_start().to_owned();
            }
        }
        if t.len() == before {
            break;
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True when two titles name the same thing: the same words once filler is
/// gone, or most of them shared.
pub(crate) fn same_title(a: &str, b: &str) -> bool {
    let (pa, pb) = (plain(a), plain(b));
    if pa.is_empty() || pb.is_empty() {
        return false;
    }
    if pa == pb {
        return true;
    }
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() {
        return false;
    }
    let shared = wa.intersection(&wb).count();
    let small = wa.len().min(wb.len());
    let union = wa.union(&wb).count();
    // "Pay electricity bill" and "Pay the electricity bill by Friday".
    (shared == small && small >= 2)
        // "Dentist" and "Dentist appointment" when one side is a single word.
        || (shared == small && small == 1 && union <= 2)
        || (shared >= 2 && shared * 10 >= union * 6)
}

/// The part of a sender that stays the same across mail apps: the address
/// if there is one, else the name.
fn sender(from: &str) -> String {
    let from = from.trim().to_lowercase();
    match (from.rfind('<'), from.rfind('>')) {
        (Some(a), Some(b)) if b > a => from[a + 1..b].trim().to_owned(),
        _ => from,
    }
}

/// True when two mails are one message seen twice: from the same sender,
/// with the same subject, sent within ten minutes of each other.
pub(crate) fn same_mail(a: &Mail, b: &Mail) -> bool {
    a.key == b.key
        || ((a.at - b.at).abs() <= 600
            && plain(&a.subject) == plain(&b.subject)
            && !plain(&a.subject).is_empty()
            && (sender(&a.from) == sender(&b.from)
                || same_title(&a.from, &b.from)
                // A text and a mail about one thing: same words, same few minutes.
                || (a.key.starts_with("sms:") != b.key.starts_with("sms:"))))
}

/// Mail and texts with every repeat dropped, keeping the first of each.
pub(crate) fn unique_mail(mail: Vec<Mail>) -> Vec<Mail> {
    let mut out: Vec<Mail> = Vec::with_capacity(mail.len());
    for m in mail {
        if !out.iter().any(|kept| same_mail(kept, &m)) {
            out.push(m);
        }
    }
    out
}

/// True when two payments are one: the same amount moving the same way
/// within fifteen minutes, from shops or accounts that don't disagree.
pub(crate) fn same_payment(
    a: (i64, i64, &str, &str, &str),
    b: (i64, i64, &str, &str, &str),
) -> bool {
    let (at_a, amount_a, kind_a, merchant_a, account_a) = a;
    let (at_b, amount_b, kind_b, merchant_b, account_b) = b;
    if amount_a != amount_b || kind_a != kind_b || (at_a - at_b).abs() > 900 {
        return false;
    }
    let shop_ok =
        merchant_a.is_empty() || merchant_b.is_empty() || same_title(merchant_a, merchant_b) || {
            // "SWIGGY" and "swiggy@icici": one name inside the other.
            let (x, y) = (merchant_a.to_lowercase(), merchant_b.to_lowercase());
            let x = x.split('@').next().unwrap_or("").trim().to_owned();
            let y = y.split('@').next().unwrap_or("").trim().to_owned();
            !x.is_empty() && !y.is_empty() && (x.contains(&y) || y.contains(&x))
        };
    let account_ok = account_a.is_empty() || account_b.is_empty() || account_a == account_b;
    shop_ok && account_ok
}

/// True when two lines of a day are the same thing: the same name at about
/// the same time. Untimed lines match on the name alone.
pub(crate) fn same_moment(
    a_title: &str,
    a_at: Option<i64>,
    b_title: &str,
    b_at: Option<i64>,
    within: i64,
) -> bool {
    let close = match (a_at, b_at) {
        (Some(x), Some(y)) => (x - y).abs() <= within,
        _ => true,
    };
    close && same_title(a_title, b_title)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(key: &str, from: &str, subject: &str, at: i64) -> Mail {
        Mail {
            key: key.into(),
            from: from.into(),
            address: String::new(),
            subject: subject.into(),
            at,
            preview: String::new(),
            link: None,
        }
    }

    #[test]
    fn titles_match_without_filler() {
        assert!(same_title(
            "Pay electricity bill",
            "Pay the electricity bill"
        ));
        assert!(same_title(
            "Pay electricity bills",
            "pay electricity bill by Friday"
        ));
        assert!(same_title("Re: Team lunch Friday", "Team lunch Friday"));
        assert!(same_title("Dentist", "Dentist appointment"));
        assert!(!same_title("Pay electricity bill", "Pay water bill"));
        assert!(!same_title("Call Asha", "Call Ravi"));
        assert!(!same_title("", "Anything"));
    }

    #[test]
    fn one_mail_seen_in_two_apps_is_one() {
        let a = mail(
            "gmail:1",
            "Amazon <ship@amazon.in>",
            "Your order has shipped",
            1_000,
        );
        let b = mail(
            "outlook:9",
            "ship@amazon.in",
            "Your order has shipped",
            1_090,
        );
        let c = mail(
            "gmail:2",
            "Amazon <ship@amazon.in>",
            "Your order has shipped",
            90_000,
        );
        assert!(same_mail(&a, &b));
        assert!(!same_mail(&a, &c), "a day apart is another order");
        let kept = unique_mail(vec![a, b, c]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].key, "gmail:1");
    }

    #[test]
    fn one_payment_told_twice_is_one() {
        let sms = (1_000, 25_000, "spent", "swiggy@icici", "1234");
        let mail = (1_300, 25_000, "spent", "SWIGGY", "1234");
        let app = (1_100, 25_000, "spent", "", "");
        assert!(same_payment(sms, mail));
        assert!(same_payment(sms, app));
        assert!(!same_payment(
            sms,
            (1_000, 25_000, "spent", "Zomato", "1234")
        ));
        assert!(!same_payment(
            sms,
            (1_000, 25_000, "spent", "swiggy", "9999")
        ));
        assert!(!same_payment(
            sms,
            (1_000, 25_000, "received", "swiggy", "1234")
        ));
        assert!(!same_payment(
            sms,
            (5_000, 25_000, "spent", "swiggy", "1234")
        ));
    }

    #[test]
    fn same_moment_needs_name_and_time() {
        assert!(same_moment("Standup", Some(100), "Standup", Some(400), 600));
        assert!(!same_moment(
            "Standup",
            Some(100),
            "Standup",
            Some(9_000),
            600
        ));
        assert!(same_moment("Pay rent", None, "Pay rent", Some(9_000), 600));
    }
}
