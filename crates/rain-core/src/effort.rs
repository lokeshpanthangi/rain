//! How much looking an ask wants, and how much was done.
//!
//! When the person asks Mira to "search at least 15" or "check 10 sites",
//! RAIN reads that number and counts the searches and pages of the reply
//! itself, so she can't stop at five and call it done (Nani, Dec 16).

use serde_json::Value;

/// The most RAIN will hold her to, however many were asked for.
const MOST: u32 = 30;
/// Times one reply is sent back to keep going.
pub(crate) const MAX_NUDGES: u32 = 6;

/// What the person asked to have checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Goal {
    /// Searches and pages, together.
    pub target: u32,
    /// Product or compare pages that have to be opened, not just seen in results.
    pub pages: u32,
    pub shopping: bool,
}

/// What this reply has looked at so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Progress {
    pub searches: u32,
    pub pages: u32,
}

impl Progress {
    pub(crate) fn checked(&self) -> u32 {
        self.searches + self.pages
    }

    /// Counts what the model's own server tools did (Claude's web search and
    /// fetch, or the OpenAI search call) in one reply's raw content.
    pub(crate) fn add_raw(&mut self, raw: &Value) {
        match raw {
            Value::Object(map) => {
                let kind = map.get("type").and_then(Value::as_str).unwrap_or("");
                if kind == "server_tool_use" {
                    match map.get("name").and_then(Value::as_str).unwrap_or("") {
                        "web_fetch" => self.pages += 1,
                        "web_search" => self.searches += 1,
                        _ => {}
                    }
                } else if kind == "web_search_call" {
                    self.searches += 1;
                } else {
                    map.values().for_each(|v| self.add_raw(v));
                }
            }
            Value::Array(items) => items.iter().for_each(|v| self.add_raw(v)),
            _ => {}
        }
    }

    /// The line a hand-off leaves in a job's brief, and reads back.
    pub(crate) fn brief_line(&self) -> String {
        format!(
            "Already checked in the chat: {} searches, {} pages opened.",
            self.searches, self.pages
        )
    }

    pub(crate) fn from_brief(brief: &str) -> Progress {
        let mut seed = Progress::default();
        if let Some(at) = brief.find("Already checked in the chat: ") {
            let rest = &brief[at + "Already checked in the chat: ".len()..];
            let nums: Vec<u32> = rest
                .split(|c: char| !c.is_ascii_digit())
                .filter(|w| !w.is_empty())
                .take(2)
                .filter_map(|w| w.parse().ok())
                .collect();
            if let [s, p] = nums[..] {
                seed.searches = s;
                seed.pages = p;
            }
        }
        seed
    }
}

/// The pages one reply has landed on, each counted once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Viewed {
    pages: Vec<(String, String)>,
}

/// How the hand-off brief heads the list of pages, and finds it again.
const VIEWED_HEAD: &str = "Pages already opened in the chat. They count toward the number asked \
for, so don't start the search over: build on these, open new ones, and reopen one only to read \
a detail you need for the answer.";

/// The most pages a brief lists.
const VIEWED_MOST: usize = 50;

impl Viewed {
    /// Notes a page; true when it's new. The same address twice, or with only
    /// a different `#part`, counts once.
    pub(crate) fn add(&mut self, url: &str, title: &str) -> bool {
        let key = url
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches('/');
        if key.is_empty() || !key.starts_with("http") {
            return false;
        }
        if self.pages.iter().any(|(u, _)| u == key) {
            return false;
        }
        self.pages.push((key.to_owned(), title.trim().to_owned()));
        true
    }

    /// Whether this address was opened, written any way (with or without
    /// "www.", a slash at the end or tracking tags).
    pub(crate) fn opened(&self, url: &str) -> bool {
        let want = crate::sources::normal(url);
        self.pages
            .iter()
            .any(|(u, _)| crate::sources::normal(u) == want)
    }

    /// How many of the opened pages are a store's product pages.
    pub(crate) fn products(&self) -> u32 {
        self.pages.iter().filter(|(u, _)| is_product_url(u)).count() as u32
    }

    /// How many pages were opened at all.
    pub(crate) fn count(&self) -> u32 {
        self.pages.len() as u32
    }

    /// The list a hand-off leaves in a job's brief.
    pub(crate) fn brief_block(&self) -> String {
        if self.pages.is_empty() {
            return String::new();
        }
        let mut out = format!("\n\n{VIEWED_HEAD}\n");
        for (url, title) in self.pages.iter().take(VIEWED_MOST) {
            let title: String = title.chars().take(90).collect();
            if title.is_empty() {
                out.push_str(&format!("- {url}\n"));
            } else {
                out.push_str(&format!("- {title} | {url}\n"));
            }
        }
        out
    }

    /// Reads the list back in the job, so those pages don't count twice.
    pub(crate) fn from_brief(brief: &str) -> Viewed {
        let mut seen = Viewed::default();
        if let Some(at) = brief.find(VIEWED_HEAD) {
            for line in brief[at + VIEWED_HEAD.len()..].lines() {
                let Some(item) = line.strip_prefix("- ") else {
                    if line.trim().is_empty() {
                        continue;
                    }
                    break;
                };
                let (title, url) = item.rsplit_once(" | ").unwrap_or(("", item));
                seen.add(url.trim(), title);
            }
        }
        seen
    }
}

/// True when an address looks like one product's own page in a store, not a
/// list, a blog or a coupon site: Amazon's /dp/, Flipkart's and Ajio's /p/,
/// Myntra's /buy and the like.
pub(crate) fn is_product_url(url: &str) -> bool {
    let l = url.to_lowercase();
    let path = l
        .split_once("://")
        .map_or(l.as_str(), |(_, rest)| rest)
        .split_once('/')
        .map_or("", |(_, p)| p);
    let path = format!("/{path}");
    [
        "/dp/",
        "/gp/product/",
        "/p/",
        "/product/",
        "/products/",
        "/buy",
        "/ip/",
        "/itm/",
    ]
    .iter()
    .any(|w| path.contains(w))
        || path.contains("pid=")
}

impl Goal {
    /// The pages that count toward `pages`: product pages when shopping.
    fn opened(&self, done: &Progress, products: u32) -> u32 {
        if self.shopping { products } else { done.pages }
    }

    pub(crate) fn met(&self, done: &Progress, products: u32) -> bool {
        done.checked() >= self.target && self.opened(done, products) >= self.pages
    }

    /// The note that sends an early answer back to work.
    pub(crate) fn nudge(&self, done: &Progress, products: u32) -> String {
        let next = if done.searches < 3 {
            "search it another way (other words, a store's or brand's name, or reviews)"
        } else if self.shopping && products < self.pages {
            "open the next product page itself on a store's site (not a list, blog or coupon \
             page) and note its price, rating and stock"
        } else if done.pages < self.pages.max(3) {
            if self.shopping {
                "open the next product page from your results and note its price and rating"
            } else {
                "open the next most useful page from your results"
            }
        } else {
            "search or open the next one you haven't checked"
        };
        let shop = if self.shopping {
            format!(", {products} of them product pages, {} needed", self.pages)
        } else {
            String::new()
        };
        format!(
            "[A check from RAIN, not from the person: they asked you to check {}; so far {} \
             searches and {} pages opened{shop} ({} of {} checked). Next: {next}. Keep going with your \
             tools until you reach {}. Don't ask whether to go on and don't answer yet. They \
             haven't seen your answer above, so never mention, correct or apologise for it. \
             Don't mention this note.]",
            self.target,
            done.searches,
            done.pages,
            done.checked(),
            self.target,
            self.target,
        )
    }

    /// Small steps for the reply to work through, added to the instructions.
    pub(crate) fn checklist(&self) -> String {
        let mut steps = vec![
            "Search it at least three different ways: other words, a store's or brand's name, \
             reviews."
                .to_owned(),
        ];
        if self.pages > 0 {
            steps.push(format!(
                "Open the top {} {} pages themselves, not just the results, and note each one's \
                 name, price, rating and site.",
                self.pages,
                if self.shopping { "product" } else { "result" }
            ));
        }
        steps.push(format!(
            "Keep going until you've checked {} in all. RAIN counts each search and each page \
             you open, and the answer waits until you get there.",
            self.target
        ));
        steps.push(
            "Then answer once: your pick first, with the real price, rating and link from the \
             page you opened, then the next few. No question at the end about opening or \
             checking more."
                .to_owned(),
        );
        let list: Vec<String> = steps
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {s}", i + 1))
            .collect();
        format!(
            "\n\n# This ask, step by step\nThey asked you to check {}. Work through it in small \
             steps:\n{}",
            self.target,
            list.join("\n")
        )
    }
}

/// The person's own words in a job's brief, without what the chat wrote.
/// The [Sent …] note on their message is left out too: its date isn't a count.
pub(crate) fn asked_part(asked: &str) -> &str {
    let words = match asked.strip_prefix("The person asked: ") {
        Some(rest) => rest.split("\n\n").next().unwrap_or(rest),
        None => asked,
    };
    match words.rfind("[Sent ") {
        Some(at) => words[..at].trim_end(),
        None => words,
    }
}

const NUMBER_WORDS: &[(&str, u32)] = &[
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("dozen", 12),
    ("fifteen", 15),
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
];

/// Words before a number that make it a count of things to look at.
const LOOK_WORDS: &[&str] = &[
    "least", "top", "check", "search", "compare", "find", "look", "through", "minimum", "browse",
    "visit", "open", "read", "scan", "research", "try", "explore",
];

/// Words after a number that name what's to be looked at.
const UNITS: &[&str] = &[
    "sources", "sites", "websites", "links", "pages", "results", "options", "products", "stores",
    "shops", "listings", "reviews", "items", "brands", "models", "searches", "places", "articles",
    "sellers", "choices", "picks",
];

/// Words after a number that make it a time, an amount or a size instead.
const NOT_A_COUNT: &[&str] = &[
    "min",
    "mins",
    "minute",
    "minutes",
    "hour",
    "hours",
    "hr",
    "hrs",
    "day",
    "days",
    "week",
    "weeks",
    "month",
    "months",
    "year",
    "years",
    "sec",
    "secs",
    "seconds",
    "am",
    "pm",
    "km",
    "kg",
    "g",
    "gb",
    "mb",
    "rs",
    "rupees",
    "inr",
    "lakh",
    "k",
    "percent",
    "times",
    "pm",
    "o",
    "clock",
    "people",
    "kids",
    "persons",
    "jan",
    "january",
    "feb",
    "february",
    "mar",
    "march",
    "apr",
    "april",
    "may",
    "jun",
    "june",
    "jul",
    "july",
    "aug",
    "august",
    "sep",
    "sept",
    "september",
    "oct",
    "october",
    "nov",
    "november",
    "dec",
    "december",
    "st",
    "nd",
    "rd",
    "th",
];

/// Words before a number that make it a price or a limit.
const PRICE_BEFORE: &[&str] = &[
    "rs", "inr", "under", "below", "above", "over", "within", "budget", "upto",
];

const SHOPPING: &[&str] = &[
    "buy", "buying", "price", "prices", "priced", "cheapest", "cheap", "deal", "deals", "purchase",
    "shop", "shopping", "flipkart", "amazon", "myntra", "ajio", "meesho", "nykaa", "croma",
    "product", "products", "budget", "rs", "inr",
];

/// Words of a trip: fares live on booking sites, not on a store's product page.
const TRAVEL: &[&str] = &[
    "flight", "flights", "fly", "train", "trains", "bus", "buses", "hotel", "hotels", "ticket",
    "tickets", "fare", "fares", "airline", "airlines", "stay", "stays", "trip",
];

const COMPARE: &[&str] = &[
    "compare",
    "comparison",
    "best",
    "review",
    "reviews",
    "rated",
    "vs",
    "versus",
];

/// What the person's words ask to have checked, if they give a number.
pub(crate) fn goal(asked: &str) -> Option<Goal> {
    let lower = asked.to_lowercase();
    // Keep the money signs as words of their own.
    let spaced = lower.replace(['₹', '$'], " rs ").replace('%', " percent ");
    let words: Vec<&str> = spaced
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let value = |w: &str| -> Option<u32> {
        if w.chars().all(|c| c.is_ascii_digit()) && w.len() <= 3 {
            w.parse().ok()
        } else {
            NUMBER_WORDS.iter().find(|(n, _)| *n == w).map(|(_, v)| *v)
        }
    };
    let mut best: Option<u32> = None;
    let mut last_taken: Option<usize> = None;
    for (i, word) in words.iter().enumerate() {
        let Some(n) = value(word) else { continue };
        let after = words.get(i + 1).copied().unwrap_or("");
        let before = if i > 0 { words[i - 1] } else { "" };
        if NOT_A_COUNT.contains(&after) || PRICE_BEFORE.contains(&before) {
            continue;
        }
        let behind = &words[i.saturating_sub(4)..i];
        let ahead = &words[i + 1..(i + 3).min(words.len())];
        let looks = behind.iter().any(|w| LOOK_WORDS.contains(w))
            || ahead.iter().any(|w| UNITS.contains(w))
            // "10 to 15 or 30": a number joined to one already taken.
            || last_taken.is_some_and(|t| i - t <= 2 && matches!(before, "to" | "or" | "and"));
        if !looks {
            continue;
        }
        last_taken = Some(i);
        if (3..=50).contains(&n) {
            best = Some(best.map_or(n, |b| b.max(n)));
        }
    }
    let target = best?.min(MOST);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    // "under 1500": a price limit means things to buy.
    let priced = words.windows(2).any(|w| {
        PRICE_BEFORE.contains(&w[0]) && w[1].len() >= 3 && w[1].chars().all(|c| c.is_ascii_digit())
    });
    let shopping = (has(SHOPPING) || priced) && !has(TRAVEL);
    let pages = if has(SHOPPING) || priced || has(COMPARE) {
        (target / 5).clamp(3, 6).min(target)
    } else {
        0
    };
    Some(Goal {
        target,
        pages,
        shopping,
    })
}

/// Whether the person's words ask for looking things up at all.
pub(crate) fn asks_to_look(asked: &str) -> bool {
    let lower = asked.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().any(|w| {
        matches!(
            *w,
            "search"
                | "find"
                | "check"
                | "compare"
                | "research"
                | "look"
                | "best"
                | "cheapest"
                | "options"
                | "reviews"
                | "recommend"
                | "suggest"
        )
    })
}

/// Whether an answer to these words needs pages opened, not just search
/// results read: prices, fares, stock and "the best one" go stale in
/// snippets. True for an ask to look that shops, compares or travels.
pub(crate) fn wants_pages(asked: &str) -> bool {
    if !asks_to_look(asked) {
        return false;
    }
    let lower = asked.to_lowercase().replace(['₹', '$'], " rs ");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words
        .iter()
        .any(|w| SHOPPING.contains(w) || COMPARE.contains(w) || TRAVEL.contains(w))
}

/// Sends back an answer given from search results alone, when the ask needed
/// prices, fares or a pick checked on the pages themselves.
pub(crate) const OPEN_PAGES: &str = "[A check from RAIN, not from the person: you answered from \
search results alone and opened no page. Prices, fares and stock in results are often out of \
date. Open the two or three most useful pages now: a store's own product pages, or for a trip \
two booking or airline sites' results for that date (in the browser when a fetch shows no \
fares). Compare what they show, then give the finished answer from those pages, with the site \
for each price. They haven't seen your answer above, so never mention, correct or apologise for \
it, and don't mention this note.]";

/// The note when a reply asks whether to do the looking it was asked for.
pub(crate) const DO_IT: &str = "[A check from RAIN, not from the person: you ended by asking \
whether to open, check or search something, but they already asked you to do this work. Do it \
now with your tools, then give the finished answer. Don't ask again. They haven't seen your \
answer above, so never mention, correct or apologise for it, and don't mention this note.]";

/// Sends an answer back when its pick comes from a search result whose page
/// was never opened: prices and stock in snippets are often out of date.
pub(crate) fn open_pick(url: &str) -> String {
    format!(
        "[A check from RAIN, not from the person: your pick links to {url}, but that page was \
         never opened, only seen in search results. Open it now (fetch it, or open it in the \
         browser), check the price, rating and that it's in stock, then give the finished \
         answer from what the page says. They haven't seen your answer above, so never \
         mention, correct or apologise for it, and don't mention this note.]"
    )
}

/// Addresses that the model's own fetch tool opened, in one reply's raw content.
pub(crate) fn fetched_in_raw(raw: &Value, out: &mut Vec<String>) {
    match raw {
        Value::Object(map) => {
            let kind = map.get("type").and_then(Value::as_str).unwrap_or("");
            let name = map.get("name").and_then(Value::as_str).unwrap_or("");
            if kind == "server_tool_use" && name == "web_fetch" {
                if let Some(u) = map
                    .get("input")
                    .and_then(|i| i.get("url"))
                    .and_then(Value::as_str)
                {
                    out.push(u.to_owned());
                }
            } else {
                map.values().for_each(|v| fetched_in_raw(v, out));
            }
        }
        Value::Array(items) => items.iter().for_each(|v| fetched_in_raw(v, out)),
        _ => {}
    }
}

/// Whether a reply ends by offering to do more looking ("Shall I open the
/// Flipkart page?") rather than doing it. Offers to buy, book, pay or send
/// are left alone: those wait for the person's yes.
pub(crate) fn ends_with_look_offer(reply: &str) -> bool {
    let text = reply.trim();
    if !text.ends_with('?') {
        return false;
    }
    let body = &text[..text.len() - 1];
    let start = body.rfind(['.', '!', '?', '\n']).map_or(0, |at| at + 1);
    let last = body[start..].to_lowercase();
    let offers = [
        "shall i",
        "should i",
        "want me to",
        "would you like me to",
        "do you want me to",
        "can i",
        "may i",
        "would you like me",
    ];
    if !offers.iter().any(|o| last.contains(o)) {
        return false;
    }
    let words: Vec<&str> = last
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    has(&[
        "open", "check", "look", "search", "compare", "fetch", "visit", "find", "browse", "read",
        "dig", "explore", "pull",
    ]) && !has(&[
        "buy", "order", "book", "pay", "send", "checkout", "purchase", "place", "sign", "add",
        "cart", "reserve", "delete", "post",
    ])
}

/// The reply without a closing offer to do more ("Want me to set up a
/// checklist?"), which the instructions rule out and small models still add.
/// Offers to buy, book, pay or send stay: those wait for the person's yes.
/// None when there is nothing to drop, or the offer is the whole reply.
pub(crate) fn drop_closing_offer(reply: &str) -> Option<String> {
    let text = reply.trim_end();
    let body = text.strip_suffix('?')?;
    let start = body.rfind(['.', '!', '?', '\n']).map_or(0, |at| at + 1);
    let last = body[start..].trim().to_lowercase();
    let offers = [
        "want me to",
        "would you like me to",
        "do you want me to",
        "shall i also",
        "should i also",
        "let me know if you",
        "should i save",
        "shall i save",
        "should i remember",
        "should i note",
        "anything you need",
        "anything else you need",
        "anything i can",
        "anything else i can",
        "need anything else",
        "need help with anything",
        "what else can i",
    ];
    if !offers.iter().any(|o| {
        last.starts_with(o)
            || last.contains(&format!(", {o}"))
            || last.contains(&format!(" or {o}"))
            || last.contains(&format!("? {o}"))
    }) {
        return None;
    }
    let words: Vec<&str> = last
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let commits = [
        "buy", "order", "book", "pay", "send", "checkout", "purchase", "place", "reserve",
        "delete", "post", "sign", "cancel",
    ];
    if words.iter().any(|w| commits.contains(w)) {
        return None;
    }
    let mut kept = text[..start].trim_end();
    while let Some(rest) = kept.strip_suffix(crate::bubbles::NEXT) {
        kept = rest.trim_end();
    }
    (!kept.is_empty()).then(|| kept.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closing_offer_is_dropped_and_a_real_ask_stays() {
        assert_eq!(
            drop_closing_offer(
                "Congrats on the new job!\n[[next]]\nSaved: moving on 30 December.\n[[next]]\nWant me to set up a moving checklist or a reminder?"
            )
            .as_deref(),
            Some("Congrats on the new job!\n[[next]]\nSaved: moving on 30 December.")
        );
        assert_eq!(
            drop_closing_offer("Here are three buses. Want me to compare a few more?").as_deref(),
            Some("Here are three buses.")
        );
        assert_eq!(drop_closing_offer("Want me to look closer?"), None);
        assert_eq!(drop_closing_offer("It's ₹899. Want me to order it?"), None);
        assert_eq!(
            drop_closing_offer("Is this for your move on the 30th?"),
            None
        );
        assert_eq!(drop_closing_offer("Done. Your alarm is set."), None);
        // Seen in the second prompt test.
        assert_eq!(
            drop_closing_offer("Hey! What's up? Anything you need me to sort out tonight?")
                .as_deref(),
            Some("Hey! What's up?")
        );
        assert_eq!(
            drop_closing_offer(
                "The cheapest is ₹3,460 on IndiGo.\n[[next]]\nIs this for a trip you have planned, or should I save it for later?"
            )
            .as_deref(),
            Some("The cheapest is ₹3,460 on IndiGo.")
        );
    }

    #[test]
    fn product_pages_and_asks_that_need_pages() {
        assert!(is_product_url("https://www.amazon.in/dp/B0SW1000"));
        assert!(is_product_url(
            "https://www.flipkart.com/allen-solly-sweater/p/itm123?pid=SWT"
        ));
        assert!(is_product_url(
            "https://www.myntra.com/sweaters/thomas-scott/x/12345/buy"
        ));
        assert!(!is_product_url(
            "https://www.zoutons.com/myntra-sweaters-under-1500"
        ));
        assert!(!is_product_url("https://www.amazon.in/s?k=sweater"));
        assert!(!is_product_url("https://blog.example.com/best-sweaters"));

        assert!(wants_pages("find me cheapest flight hyd to blr on 30th"));
        assert!(wants_pages(
            "search atleast 15 and find the best sweater under 1500"
        ));
        assert!(!wants_pages("whats 18% of 2450"));
        assert!(!wants_pages("find the meaning of serendipity"));

        // Shopping: blogs and coupon pages don't count as product pages.
        let g = goal("search atleast 15 and find the best sweater under 1500").expect("goal");
        let done = Progress {
            searches: 12,
            pages: 3,
        };
        assert!(!g.met(&done, 0));
        assert!(g.nudge(&done, 0).contains("product page itself"));
        assert!(g.met(&done, 3));
        // A trip isn't shopping, so its pages count as they are.
        let g = goal("check 10 sites for the cheapest flight price").expect("goal");
        assert!(!g.shopping);
        assert!(g.met(
            &Progress {
                searches: 7,
                pages: 3
            },
            0
        ));
    }

    #[test]
    fn the_number_asked_for_is_read() {
        let g = goal("search at least 10 to 15 or 30 and find the best one").expect("goal");
        assert_eq!(g.target, 30);
        assert!(g.pages >= 3);
        let g = goal("Find me a good woollen sweater under ₹2000, check 15 sites").expect("goal");
        assert_eq!(g.target, 15);
        assert!(g.shopping);
        assert_eq!(g.pages, 3);
        assert_eq!(
            goal("give me the top five laptops").map(|g| g.target),
            Some(5)
        );
        assert_eq!(
            goal("look at 20 sources on the G20").map(|g| g.target),
            Some(20)
        );
        assert_eq!(goal("compare 8 options").map(|g| g.pages), Some(3));
    }

    #[test]
    fn times_prices_and_small_talk_are_not_counts() {
        assert_eq!(goal("remind me in 15 minutes"), None);
        assert_eq!(goal("find a sweater under 1500"), None);
        assert_eq!(goal("book a table for 4 people at 8 pm"), None);
        assert_eq!(goal("what's the weather"), None);
        assert_eq!(goal("check my mail from the last 3 days"), None);
        assert_eq!(goal("find the best one"), None);
    }

    #[test]
    fn a_big_number_is_held_to_thirty() {
        assert_eq!(goal("search at least 50 sites").map(|g| g.target), Some(30));
    }

    #[test]
    fn progress_counts_server_searches_and_fetches() {
        let raw = serde_json::json!([
            {"type": "server_tool_use", "name": "web_search", "input": {}},
            {"type": "web_search_tool_result", "content": [{"type": "web_search_result"}]},
            {"type": "server_tool_use", "name": "web_fetch", "input": {}},
            {"type": "text", "text": "hi"}
        ]);
        let mut p = Progress::default();
        p.add_raw(&raw);
        assert_eq!((p.searches, p.pages), (1, 1));
        let line = Progress {
            searches: 4,
            pages: 2,
        }
        .brief_line();
        assert_eq!(
            Progress::from_brief(&format!("x\n{line}\ny")),
            Progress {
                searches: 4,
                pages: 2
            }
        );
    }

    #[test]
    fn offers_to_look_are_caught_but_not_offers_to_buy() {
        assert!(ends_with_look_offer(
            "The Roadster one is ₹899. Shall I open the Flipkart page to check the size chart?"
        ));
        assert!(ends_with_look_offer(
            "Here are three. Want me to compare a few more?"
        ));
        assert!(!ends_with_look_offer(
            "It's ₹899. Should I add it to your cart?"
        ));
        assert!(!ends_with_look_offer("Shall I book the 7:15?"));
        assert!(!ends_with_look_offer("Here's the pick. Enjoy!"));
    }

    #[test]
    fn a_job_reads_only_the_persons_words() {
        let brief = "The person asked: check 15 sites\n\nYou started on it... 40 items";
        assert_eq!(asked_part(brief), "check 15 sites");
        let said =
            "research this\n\n[Sent Wednesday 16 December 2026, 5:20 PM where the person is]";
        assert_eq!(asked_part(said), "research this");
        assert_eq!(goal("check flights on 16 December"), None);
    }
}
