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
    /// Pages that have to be opened, not just seen in results.
    pub pages: u32,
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

impl Goal {
    pub(crate) fn met(&self, done: &Progress) -> bool {
        done.checked() >= self.target && done.pages >= self.pages
    }

    /// The note that sends an early answer back to work.
    pub(crate) fn nudge(&self, done: &Progress) -> String {
        let next = if done.searches < 3 {
            "search it another way (other words, a store's or brand's name, or reviews)"
        } else if done.pages < self.pages.max(3) {
            "open the next most useful page from your results itself and note what it shows"
        } else {
            "search or open the next one you haven't checked"
        };
        format!(
            "[A check from RAIN, not from the person: they asked you to check {}; so far {} \
             searches and {} pages opened ({} of {} checked). Next: {next}. Keep going with your \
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
                "Open the top {} pages themselves, not just the results, and note each one's \
                 name, price, rating and site.",
                self.pages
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

/// Asks that go in set steps, which a small model tends to cut short: a
/// cheapest flight (one site, then an answer) and an order (handing the
/// checkout back half done). Their steps ride on the newest message, and a
/// flight answer waits until fares were read on two sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    Flights,
    Checkout,
    Tickets,
}

/// Sites whose results a flight answer needs.
pub(crate) const FARE_SITES: usize = 2;

impl Plan {
    pub(crate) fn of(asked: &str) -> Option<Plan> {
        let q = format!(" {} ", asked.to_lowercase());
        let has = |ws: &[&str]| ws.iter().any(|w| q.contains(w));
        if has(&["flight", "fare", "plane ticket", "air ticket"])
            && !has(&[
                "status", "delayed", "pnr", "boarding", "gate", "landed", "check-in", "check in",
            ])
        {
            return Some(Plan::Flights);
        }
        let travel = has(&[
            " train", " bus ", " buses", "irctc", "redbus", " cab", " ride",
        ]);
        if !travel
            && has(&[
                "movie",
                "cinema",
                " film",
                "bookmyshow",
                "district",
                " pvr",
                " inox",
                " amb",
                " show",
            ])
            && has(&[" ticket", " tix", " seat", " book"])
        {
            return Some(Plan::Tickets);
        }
        let buys = has(&[
            " order ",
            " buy ",
            " purchase ",
            "mangwa",
            "mangao",
            "order kar",
            "order chey",
            " le lo ",
            "kharid",
            "get me ",
            " checkout",
        ]);
        let shop = has(&[
            "amazon",
            "flipkart",
            "myntra",
            "swiggy",
            "zomato",
            "blinkit",
            "zepto",
            " cod",
            "cash on",
            "pay on delivery",
            "upi",
            "cart",
        ]);
        (buys && shop).then_some(Plan::Checkout)
    }

    /// The steps, added to the newest message.
    pub(crate) fn checklist(&self) -> String {
        let steps: &[&str] = match self {
            Plan::Flights => &[
                "Open a flight site in the browser (ixigo, Cleartrip, MakeMyTrip, Goibibo or \
                 Google Flights) and search the route and date they gave.",
                "Read the results and note the cheapest few: airline, times and fare.",
                "Do the same on a second site. RAIN counts the sites whose fares you read, and \
                 the answer waits for two.",
                "Answer once: the cheapest fare you saw first, with the site, airline and times, \
                 then the next two. If they ask for a time of day, answer from the fares you \
                 read.",
            ],
            Plan::Checkout => &[
                "Find the item they named and open its page.",
                "Add it to the cart or tap Buy Now, then go through each step yourself: sign-in, \
                 address, and the way to pay they asked for (pick it on the page).",
                "On the last page, tap the button that places the order with `order` filled \
                 from that page: item, seller and total as shown. RAIN shows them the order \
                 card, and their tap on it is the yes.",
                "Then tell them in one line what waits on their tap. Don't hand a step back to \
                 them while you can still do it.",
            ],
            Plan::Tickets => &[
                "Open BookMyShow in the browser, or the app they named (District is Zomato's \
                 app for movies and events, district.in). Work out the day from the [Sent …] \
                 note.",
                "Pick one show yourself that fits what they said (day, time of day, place, kind \
                 of film). Don't ask them to choose between shows.",
                "Pick the number of seats they asked for, together, and go on to the page that \
                 pays. Choose the way to pay shown there.",
                "Tap the pay button with `order` filled from that page: film, cinema, show and \
                 total. RAIN shows them the order card, and their tap on it is the yes. Then \
                 say in one line what waits on their tap.",
            ],
        };
        let list: Vec<String> = steps
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {s}", i + 1))
            .collect();
        format!("\n\n# This ask, step by step\n{}", list.join("\n"))
    }

    /// The note that sends a flight answer back for the second site.
    pub(crate) fn nudge(sites: &[String]) -> String {
        let read = if sites.is_empty() {
            "no site yet".to_owned()
        } else {
            sites.join(", ")
        };
        format!(
            "[A check from RAIN, not from the person: fares read so far on {read}. Open another \
             flight site, search the same route and date, and read its fares before you answer. \
             They haven't seen your answer above, so never mention it. Don't mention this note.]"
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
    "least",
    "top",
    "check",
    "search",
    "compare",
    "find",
    "look",
    "through",
    "minimum",
    "browse",
    "visit",
    "open",
    "read",
    "scan",
    "research",
    "try",
    "explore",
    "atleast",
    // Telugu and Hindi, typed in English letters: "kanisam 12", "kam se kam 10".
    "kanisam",
    "kaneesam",
    "kam",
    "chudu",
    "choodu",
    "chupinchu",
    "dekh",
    "dekho",
    "dikhao",
];

/// Telugu and Hindi put the verb after the number: "12 chudu", "10 dekho".
const LOOK_AFTER: &[&str] = &[
    "chudu",
    "choodu",
    "chupinchu",
    "chuudu",
    "dekho",
    "dekh",
    "dikhao",
    "dikha",
    "compare",
    "check",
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
            || ahead.iter().any(|w| UNITS.contains(w) || LOOK_AFTER.contains(w))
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
    // Some of what was asked for is checked on the pages themselves.
    let pages = (target / 5).clamp(3, 6).min(target);
    Some(Goal { target, pages })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flights_and_orders_get_their_steps() {
        assert_eq!(
            Plan::of("cheapest flight hyd to goa on 26th?"),
            Some(Plan::Flights)
        );
        assert_eq!(Plan::of("is my indigo flight delayed? pnr X1Y2"), None);
        assert_eq!(
            Plan::of("amazon se redmi buds 6 active mangwa do, COD"),
            Some(Plan::Checkout)
        );
        assert_eq!(
            Plan::of("order the boat airdopes 141 from flipkart, cash on delivery"),
            Some(Plan::Checkout)
        );
        assert_eq!(
            Plan::of("what's a good order to watch the marvel films"),
            None
        );
        assert!(Plan::Flights.checklist().contains("second site"));
        for movie in [
            "2 tickets for a hindi movie tomorrow night pls, near gachibowli",
            "book 3 seats for orbit on saturday evening at amb",
            "ee sunday evening ki 2 tickets book chey, manchi telugu cinema edaina",
            "movie tickets for me n my gf tonite, something thriller",
            "book 2 tix on district for godavari express this friday evening",
        ] {
            assert_eq!(Plan::of(movie), Some(Plan::Tickets), "{movie}");
        }
        assert_eq!(Plan::of("train tickets hyd to vizag on 19th"), None);
        assert!(!Plan::Tickets.checklist().contains("  "));
    }

    #[test]
    fn the_number_asked_for_is_read() {
        let g = goal("search at least 10 to 15 or 30 and find the best one").expect("goal");
        assert_eq!(g.target, 30);
        assert!(g.pages >= 3);
        let g = goal("Find me a good woollen sweater under ₹2000, check 15 sites").expect("goal");
        assert_eq!(g.target, 15);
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
        for said in [
            "2000 lopu manchi earbuds chupinchu, kanisam 12 chudu",
            "earbuds 2000 lopu, 12 chudu",
            "kam se kam 12 earbuds dekho 2000 ke andar",
        ] {
            assert_eq!(goal(said).map(|g| g.target), Some(12), "{said}");
        }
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
    fn a_job_reads_only_the_persons_words() {
        let brief = "The person asked: check 15 sites\n\nYou started on it... 40 items";
        assert_eq!(asked_part(brief), "check 15 sites");
        let said =
            "research this\n\n[Sent Wednesday 16 December 2026, 5:20 PM where the person is]";
        assert_eq!(asked_part(said), "research this");
        assert_eq!(goal("check flights on 16 December"), None);
    }
}

/// What the day words in a booking ask mean, worked out by RAIN, so a
/// short "sat" or "repu" isn't read as tonight. One line for the newest
/// message, or None when it names no day.
pub(crate) fn day_hint(asked: &str, clock: &crate::assist::Clock, now: i64) -> Option<String> {
    const WEEK: [&[&str]; 7] = [
        &["mon", "monday", "somvar", "somavaram"],
        &["tue", "tues", "tuesday", "mangalvar", "mangalavaram"],
        &["wed", "wednesday", "budhvar", "budhavaram"],
        &["thu", "thur", "thurs", "thursday", "guruvar", "guruvaram"],
        &["fri", "friday", "shukravar", "shukrawar", "shukravaram"],
        &["sat", "saturday", "shanivar", "shanivaram"],
        &["sun", "sunday", "ravivar", "aadivaram", "adivaram"],
    ];
    let lower = asked.to_lowercase();
    let booking = [
        "ticket", "tix", "book", "bus", "train", "flight", "cab", "ride", "show", "movie", "table",
        "seat",
    ]
    .iter()
    .any(|w| lower.contains(w));
    if !booking {
        return None;
    }
    let today = clock.day(now);
    let start = clock.day_start(&today)?;
    // 1 January 1970 was a Thursday: Monday is 0 here.
    let local_days = (start + i64::from(clock.offset_minutes) * 60 + 43_200).div_euclid(86_400);
    let weekday_now = (local_days + 3).rem_euclid(7) as usize;
    let mut said: Vec<String> = Vec::new();
    for w in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let ahead = if let Some(i) = WEEK.iter().position(|names| names.contains(&w)) {
            Some(((i + 7 - weekday_now) % 7) as i64)
        } else {
            match w {
                "today" | "tonight" | "tonite" | "aaj" | "eeroju" => Some(0),
                "tomorrow" | "tmrw" | "tmr" | "tomo" | "kal" | "repu" | "repu's" => Some(1),
                _ => None,
            }
        };
        if let Some(n) = ahead {
            let day = clock.day(start + n * 86_400 + 3_600);
            let line = format!("\"{w}\" is {}", clock.date_line(&day));
            if !said.contains(&line) {
                said.push(line);
            }
        }
    }
    (!said.is_empty()).then(|| format!("\n[Days in their words, from RAIN: {}.]", said.join("; ")))
}

#[cfg(test)]
mod day_hint_tests {
    #[test]
    fn short_day_words_get_their_dates() {
        let clock = crate::assist::Clock {
            offset_minutes: 330,
            ..Default::default()
        };
        // Wednesday 16 December 2026, 11:00 IST.
        let now = 1_797_399_000;
        let hint = super::day_hint(
            "something thriller ki 2 tickets sat near gachibowli",
            &clock,
            now,
        )
        .expect("a hint");
        assert!(hint.contains("\"sat\" is Saturday, 19 December"), "{hint}");
        let repu = super::day_hint("repu warangal ki bus chudu", &clock, now).expect("hint");
        assert!(repu.contains("Thursday, 17 December"), "{repu}");
        let wed = super::day_hint("movie tickets for wed", &clock, now).expect("hint");
        assert!(wed.contains("Wednesday, 16 December"), "{wed}");
        assert!(super::day_hint("is the sun out on sat", &clock, now).is_none());
    }
}
