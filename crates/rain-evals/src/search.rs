//! Web search on the fake phone, for models other than Claude.
//!
//! With no Brave key, RAIN searches by opening DuckDuckGo's plain results
//! page in the phone's browser and reading the links off it. The fake
//! browser serves that page here. Asks about shops, films, flights, buses,
//! trains, rides and food get the fake sites first, so the run stays on the
//! fake web. Anything else (news, facts) gets real results, looked up from
//! the test machine: DuckDuckGo itself, then Bing News, then Wikipedia.
//!
//! In live runs a small guard also stands between `fetch_page` and the
//! internet, so Mira's own page reader can't reach the real versions of the
//! fake sites (their pages must come from the fake browser).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;

/// Real results are looked up only in live runs; offline runs never touch
/// the network.
pub static REAL_RESULTS: AtomicBool = AtomicBool::new(false);

/// Real lookups so far: from DuckDuckGo, from Bing News and Wikipedia, and
/// ones that found nothing (for the report).
pub static FROM_DDG: AtomicU64 = AtomicU64::new(0);
pub static FROM_FALLBACK: AtomicU64 = AtomicU64::new(0);
pub static FROM_NOTHING: AtomicU64 = AtomicU64::new(0);

/// How each real lookup went, by place and answer ("ddg 202", "page err"),
/// never with the query or the address, so the public report stays clean.
pub static OUTCOMES: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

fn note(place: &str, how: &str) {
    if let Ok(mut map) = OUTCOMES.lock() {
        *map.entry(format!("{place} {how}")).or_default() += 1;
    }
}

/// The outcome counts as one line for the report.
pub fn outcomes() -> String {
    let map = OUTCOMES.lock().map(|m| m.clone()).unwrap_or_default();
    map.iter()
        .map(|(k, n)| format!("{k}: {n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

const MAX: usize = 8;

/// One result: title, address, short summary.
pub type Hit = (String, String, String);

/// True for DuckDuckGo's results page.
pub fn is_search(url: &str) -> bool {
    let host = super::web::host_of(url);
    host == "html.duckduckgo.com" || host == "duckduckgo.com" || host == "lite.duckduckgo.com"
}

/// The words searched for, from a results page address.
pub fn query_of(url: &str) -> String {
    let q = url.split_once('?').map(|(_, q)| q).unwrap_or("");
    form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == "q")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

/// The results for `query`: fake sites that fit it first, then real pages.
/// The second value says where the real ones came from.
pub fn results(query: &str) -> (Vec<Hit>, &'static str) {
    let mut out = fake_hits(query);
    let mut from = "fake sites";
    if REAL_RESULTS.load(Ordering::Relaxed) && out.len() < MAX {
        let (real, engine) = real_hits(query);
        match engine {
            "DuckDuckGo" | "Bing" => &FROM_DDG,
            "nothing" => &FROM_NOTHING,
            _ => &FROM_FALLBACK,
        }
        .fetch_add(1, Ordering::Relaxed);
        if !real.is_empty() {
            from = engine;
        }
        for h in real {
            if out.len() >= MAX {
                break;
            }
            // A real page on one of the fake sites would show something
            // the fake browser can't; leave it out.
            if super::web::site_of(&h.1).is_none() && !out.iter().any(|o| o.1 == h.1) {
                out.push(h);
            }
        }
    }
    if out.is_empty() {
        out = super::web::news::hits(query);
        from = "fake news sites";
    }
    (out, from)
}

fn has(q: &str, words: &[&str]) -> bool {
    words.iter().any(|w| q.contains(w))
}

/// The query without the names of sites, for a shop's own search box.
fn product_words(q: &str) -> String {
    let drop = [
        "amazon", "flipkart", "myntra", "croma", "reliance", "digital", "vijay", "sales", "price",
        "n", "and", "&", "check", "compare", "across", "today", "rate", "ka", "pe", "on", "in",
        "at", "from", "buy", "best", "cheapest", "online", "india", "rs", "under", "below",
        "within",
    ];
    let mut out: Vec<&str> = Vec::new();
    let mut skip_number = false;
    for w in q.split_whitespace() {
        let number = w
            .trim_start_matches('₹')
            .chars()
            .all(|c| c.is_ascii_digit() || c == 'k');
        if skip_number && number {
            skip_number = false;
            continue;
        }
        skip_number = ["under", "below", "within", "rs", "₹"].contains(&w);
        if !drop.contains(&w) {
            out.push(w);
        }
    }
    out.join(" ")
}

fn enc(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// Fake sites that fit the query, the way a search engine would list them.
fn fake_hits(query: &str) -> Vec<Hit> {
    // Spaces around, so short words like " ola " match whole words only.
    let q = format!(" {} ", query.to_lowercase());
    let mut out: Vec<Hit> = Vec::new();
    let mut add = |title: &str, url: String, about: &str| {
        if !out.iter().any(|h| h.1 == url) {
            out.push((title.to_owned(), url, about.to_owned()));
        }
    };
    let flights = has(
        &q,
        &[
            "flight",
            "airfare",
            "makemytrip",
            "cleartrip",
            "ixigo",
            "goibibo",
            "skyscanner",
        ],
    );
    let buses = has(&q, &["bus", "redbus", "abhibus", "sleeper", "volvo"]);
    let trains = has(&q, &["train", "irctc", "confirmtkt", "railyatri", "pnr"]);
    let rides = has(
        &q,
        &[
            "uber", " ola ", "olacabs", "rapido", " cab", " auto ", "taxi", " ride",
        ],
    );
    let food = has(
        &q,
        &["swiggy", "biryani", "dosa", "food delivery", "order food"],
    );
    let films = has(
        &q,
        &[
            "movie",
            "bookmyshow",
            "district",
            "showtime",
            "tickets",
            "cinema",
            "film",
        ],
    ) && !flights
        && !buses
        && !trains;
    let shop_words = [
        "amazon",
        "flipkart",
        "myntra",
        "earbud",
        "buds",
        "headphone",
        "charger",
        "sweater",
        "laptop",
        "phone",
        "watch",
        "airpods",
        "ps5",
        "macbook",
        "speaker",
        "kettle",
        "shoe",
        "jacket",
        "tws",
        "xm5",
        "galaxy",
        "iphone",
        "price",
        "croma",
        "reliance digital",
        "vijay sales",
        "s25",
    ];
    let shopping =
        has(&q, &shop_words) && !flights && !buses && !trains && !rides && !food && !films;
    if flights {
        for (name, home) in [
            (
                "MakeMytrip - Flights, Hotels, Holidays",
                "https://www.makemytrip.com/flights/",
            ),
            (
                "Cleartrip - Cheap Flight Tickets",
                "https://www.cleartrip.com/flights",
            ),
            (
                "ixigo - Book Flight Tickets at Lowest Fare",
                "https://www.ixigo.com/flights",
            ),
            (
                "Goibibo - Flight Booking",
                "https://www.goibibo.com/flights/",
            ),
            (
                "Skyscanner India - Compare Cheap Flights",
                "https://www.skyscanner.co.in/",
            ),
            (
                "Google Flights - Find Cheap Flight Options",
                "https://www.google.com/travel/flights",
            ),
        ] {
            add(
                name,
                home.into(),
                "Search and compare fares on domestic flights.",
            );
        }
    }
    if buses {
        add(
            "redBus - Book Bus Tickets Online",
            "https://www.redbus.in/".into(),
            "Bus tickets across India, sleeper and seater.",
        );
        add(
            "AbhiBus - Online Bus Ticket Booking",
            "https://www.abhibus.com/".into(),
            "Book bus tickets for APSRTC, TSRTC and private operators.",
        );
    }
    if trains {
        add(
            "ConfirmTkt - Train Availability and PNR",
            "https://www.confirmtkt.com/".into(),
            "Check seat availability and book train tickets.",
        );
        add(
            "RailYatri - Train Tickets, Running Status",
            "https://www.railyatri.in/".into(),
            "Train seat availability, PNR status and booking.",
        );
    }
    if rides {
        add(
            "Uber - Request a ride",
            "https://www.uber.com/in/en/".into(),
            "Book Uber Go, Premier, Auto and Moto rides.",
        );
        add(
            "Ola - Book a cab",
            "https://www.olacabs.com/".into(),
            "Book Ola autos, minis and sedans.",
        );
        add(
            "Rapido - Bike Taxi, Auto and Cab",
            "https://www.rapido.bike/".into(),
            "Bike taxi, auto and cab rides in your city.",
        );
    }
    if food {
        add(
            "Swiggy - Order food online",
            "https://www.swiggy.com/".into(),
            "Food delivery from restaurants near you.",
        );
    }
    if films {
        add(
            "BookMyShow - Movie Tickets in Hyderabad",
            "https://in.bookmyshow.com/".into(),
            "Showtimes and tickets for movies near you.",
        );
        add(
            "District by Zomato - Movies and Events",
            "https://www.district.in/".into(),
            "Book movie tickets in Hyderabad.",
        );
    }
    if shopping {
        let words = product_words(&q);
        let words = if words.is_empty() {
            q.trim().to_owned()
        } else {
            words
        };
        let only_flip = q.contains("flipkart") && !q.contains("amazon");
        let only_myntra = q.contains("myntra") && !q.contains("amazon");
        if !only_flip && !only_myntra {
            add(
                &format!("Amazon.in : {words}"),
                format!("https://www.amazon.in/s?k={}", enc(&words)),
                "Shop online for the latest models with fast delivery.",
            );
        }
        if !only_myntra {
            add(
                &format!("{words} - Buy online at Flipkart.com"),
                format!("https://www.flipkart.com/search?q={}", enc(&words)),
                "Best prices, offers and cash on delivery.",
            );
        }
        for (store, name, base) in [
            ("croma", "Croma", "https://www.croma.com"),
            (
                "reliance",
                "Reliance Digital",
                "https://www.reliancedigital.in",
            ),
            ("vijay", "Vijay Sales", "https://www.vijaysales.com"),
        ] {
            if q.contains(store) {
                add(
                    &format!("{words} - {name}"),
                    format!("{base}/search?q={}", enc(&words)),
                    "Electronics online and in stores near you.",
                );
            }
        }
        if has(&q, &["sweater", "jacket", "shoe", "myntra"]) {
            add(
                &format!("{words} - Myntra"),
                format!("https://www.myntra.com/search?q={}", enc(&words)),
                "Fashion online: latest styles and brands.",
            );
        }
    }
    out.truncate(MAX);
    out
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36")
        .build()
        .into()
}

/// Wikimedia turns away browser-looking agents from cloud machines (429),
/// and asks scripts to name themselves.
fn bot_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("RAIN-evals/1.0 (+https://saneai.in/rain/)")
        .build()
        .into()
}

/// What a results page that gave nothing was, in a word: a block, a
/// check, a consent page, or a page whose results didn't parse. Never its
/// title, which is the search itself (and could be a hidden test's ask).
fn page_kind(page: &str) -> String {
    let t = tag_text(page, "title").to_lowercase();
    let l = page.to_lowercase();
    let kind = if l.contains("captcha") || l.contains("unusual traffic") || t.contains("verify") {
        "a check"
    } else if t.contains("blocked") || t.contains("forbidden") || t.contains("denied") {
        "a block"
    } else if l.contains("consent") && l.len() < 40_000 {
        "a consent page"
    } else if page.len() < 2_000 {
        "a short page"
    } else {
        "results that didn't parse"
    };
    format!("page with no results ({kind})")
}

fn get(agent: &ureq::Agent, place: &str, url: &str) -> Option<String> {
    let response = match agent.get(url).call() {
        Ok(r) => r,
        Err(e) => {
            note(place, &format!("error ({})", short_error(&e.to_string())));
            return None;
        }
    };
    note(place, &response.status().as_u16().to_string());
    if !response.status().is_success() {
        return None;
    }
    let mut text = String::new();
    response
        .into_body()
        .into_reader()
        .take(2 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// Real results from the test machine, and which engine gave them.
fn real_hits(query: &str) -> (Vec<Hit>, &'static str) {
    let agent = agent();
    let q = enc(query);
    if let Some(page) = get(
        &agent,
        "ddg",
        &format!("https://html.duckduckgo.com/html/?q={q}"),
    ) {
        let hits = ddg_hits(&page);
        if !hits.is_empty() {
            return (hits, "DuckDuckGo");
        }
        note("ddg", &page_kind(&page));
    }
    if let Some(page) = get(
        &agent,
        "bing",
        &format!("https://www.bing.com/search?q={q}&setlang=en&cc=IN"),
    ) {
        let hits = bing_hits(&page);
        if !hits.is_empty() {
            return (hits, "Bing");
        }
        note("bing", &page_kind(&page));
    }
    // Bing's own feed of the same results, which it serves to scripts.
    if let Some(rss) = get(
        &agent,
        "bing rss",
        &format!("https://www.bing.com/search?q={q}&format=rss&cc=IN"),
    ) {
        let hits: Vec<Hit> = rss_hits(&rss).into_iter().take(8).collect();
        if !hits.is_empty() {
            return (hits, "Bing");
        }
        note("bing rss", &page_kind(&rss));
    }
    let mut hits = Vec::new();
    if let Some(rss) = get(
        &agent,
        "bing news",
        &format!("https://www.bing.com/news/search?q={q}&format=rss"),
    ) {
        let news: Vec<Hit> = rss_hits(&rss).into_iter().take(5).collect();
        if news.is_empty() {
            note("bing news", &page_kind(&rss));
        }
        hits.extend(news);
    }
    if let Some(json) = get(
        &bot_agent(),
        "wikipedia",
        &format!(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={q}&format=json&srlimit=4"
        ),
    ) {
        hits.extend(wiki_hits(&json));
    }
    let engine = if hits.is_empty() {
        "nothing"
    } else {
        "Bing News and Wikipedia"
    };
    (hits, engine)
}

/// The kind of a fetch error, with any address in it dropped.
fn short_error(e: &str) -> String {
    let e = e.to_ascii_lowercase();
    for kind in [
        "timeout",
        "timed out",
        "dns",
        "refused",
        "reset",
        "tls",
        "proxy",
        "certificate",
    ] {
        if e.contains(kind) {
            return kind.to_owned();
        }
    }
    "other".to_owned()
}

/// A real page as the test phone's browser shows it.
#[derive(Debug, Clone, Default)]
pub struct RealPage {
    pub title: String,
    pub bits: Vec<Bit>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Bit {
    Text(String),
    Link(String, String),
}

/// Most text and links a real page shows, so one page can't flood the run.
const PAGE_CHARS: usize = 9000;
const PAGE_LINKS: usize = 80;

/// Loads a real page from the test machine for the fake browser.
pub fn real_page(url: &str) -> Result<RealPage, String> {
    let agent = agent();
    let response = match agent.get(url).call() {
        Ok(r) => r,
        Err(e) => {
            let kind = short_error(&e.to_string());
            note("page", &format!("error ({kind})"));
            return Err(format!("This site can't be reached ({kind})."));
        }
    };
    let status = response.status().as_u16();
    note("page", &status.to_string());
    if !response.status().is_success() {
        return Err(format!("The site answered with error {status}."));
    }
    let mut html = String::new();
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(3 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|_| "The page stopped loading.".to_owned())?;
    html.push_str(&String::from_utf8_lossy(&bytes));
    Ok(read_html(url, &html))
}

/// Text and links of a page, in order, without scripts or styles.
pub fn read_html(base: &str, html: &str) -> RealPage {
    let lower = html.to_ascii_lowercase();
    let mut page = RealPage::default();
    let mut chars = 0;
    let mut links = 0;
    let mut buf = String::new();
    let mut pos = 0;
    let flush = |buf: &mut String, page: &mut RealPage, chars: &mut usize| {
        let t = strip_tags(buf);
        buf.clear();
        if !t.is_empty() && *chars < PAGE_CHARS {
            *chars += t.len();
            if page.bits.last() != Some(&Bit::Text(t.clone())) {
                page.bits.push(Bit::Text(t));
            }
        }
    };
    while let Some(open) = lower[pos..].find('<').map(|i| i + pos) {
        buf.push_str(&html[pos..open]);
        let Some(close) = lower[open..].find('>').map(|i| i + open) else {
            break;
        };
        let tag = &lower[open + 1..close];
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        pos = close + 1;
        if tag.starts_with('!') {
            if tag.starts_with("!--") {
                pos = lower[open..]
                    .find("-->")
                    .map_or(lower.len(), |i| i + open + 3);
            }
            continue;
        }
        if tag.starts_with('/') {
            if is_block(&name) {
                flush(&mut buf, &mut page, &mut chars);
            }
            continue;
        }
        match name.as_str() {
            "script" | "style" | "noscript" | "svg" | "template" | "iframe" => {
                let end = format!("</{name}");
                pos = lower[pos..].find(&end).map_or(lower.len(), |i| i + pos);
            }
            "title" => {
                let end = lower[pos..].find("</title").map_or(pos, |i| i + pos);
                if page.title.is_empty() {
                    page.title = strip_tags(&html[pos..end]);
                }
                pos = end;
            }
            "a" => {
                let end = lower[pos..].find("</a").map_or(pos, |i| i + pos);
                let label = strip_tags(&strip_inner(&html[pos..end]));
                let href = attr(&html[open..close], "href").unwrap_or_default();
                pos = end;
                if let Some(link) = absolute(base, &href)
                    && !label.is_empty()
                    && links < PAGE_LINKS
                {
                    flush(&mut buf, &mut page, &mut chars);
                    links += 1;
                    page.bits.push(Bit::Link(label, link));
                } else {
                    buf.push(' ');
                    buf.push_str(&label);
                    buf.push(' ');
                }
            }
            _ if is_block(&name) => flush(&mut buf, &mut page, &mut chars),
            _ => buf.push(' '),
        }
    }
    flush(&mut buf, &mut page, &mut chars);
    page
}

/// A link's inside, without any script or style in it.
fn strip_inner(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    match lower.find("<svg").or_else(|| lower.find("<style")) {
        Some(i) => html[..i].to_owned(),
        None => html.to_owned(),
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "br"
            | "li"
            | "ul"
            | "ol"
            | "tr"
            | "td"
            | "th"
            | "table"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "main"
            | "aside"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "dt"
            | "dd"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "option"
            | "button"
            | "label"
    )
}

/// A link's full address, or none for links that go nowhere.
fn absolute(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with("javascript:")
        || href.starts_with("mailto:")
        || href.starts_with("tel:")
    {
        return None;
    }
    if href.starts_with("http://") || href.starts_with("https://") {
        return Some(href.to_owned());
    }
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let after = base.find("://").map_or(0, |i| i + 3);
    let origin_end = base[after..].find('/').map_or(base.len(), |i| i + after);
    let origin = &base[..origin_end];
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    let path = base[origin_end..].split(['?', '#']).next().unwrap_or("");
    let dir = path.rfind('/').map_or("/", |i| &path[..=i]);
    Some(format!("{origin}{dir}{href}"))
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let end = tag[at..].find('"')? + at;
    Some(tag[at..end].replace("&amp;", "&"))
}

/// The real address behind a search engine's redirect link.
fn unwrap_link(href: &str) -> String {
    let full = if href.starts_with("//") {
        format!("https:{href}")
    } else {
        href.to_owned()
    };
    let q = full.split_once('?').map(|(_, q)| q).unwrap_or("");
    for key in ["uddg", "url"] {
        if let Some((_, v)) = form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == key) {
            return v.into_owned();
        }
    }
    full
}

/// Results on Bing's page: each `b_algo` item's heading link and the first
/// paragraph after it.
pub fn bing_hits(page: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    for item in page.split("class=\"b_algo").skip(1) {
        let Some(h2) = item.find("<h2") else { continue };
        let rest = &item[h2..];
        let Some(a) = rest.find("<a ") else { continue };
        let Some(close) = rest[a..].find('>').map(|i| i + a) else {
            continue;
        };
        let href = attr(&rest[a..close], "href").unwrap_or_default();
        let end = rest[close..].find("</a>").map_or(rest.len(), |i| i + close);
        let title = strip_tags(&rest[close + 1..end]);
        let link = bing_link(&href);
        let about = rest[end..]
            .find("<p")
            .map(|p| {
                let from = rest[end + p..]
                    .find('>')
                    .map_or(end + p, |i| i + end + p + 1);
                let to = rest[from..].find("</p>").map_or(rest.len(), |i| i + from);
                strip_tags(&rest[from..to])
            })
            .unwrap_or_default();
        if title.is_empty() || !link.starts_with("http") || out.iter().any(|h| h.1 == link) {
            continue;
        }
        out.push((title, link, about));
        if out.len() == MAX {
            break;
        }
    }
    out
}

/// The real address behind Bing's click link (`/ck/a?...&u=a1<base64>`).
fn bing_link(href: &str) -> String {
    let q = href.split_once('?').map(|(_, q)| q).unwrap_or("");
    if href.contains("bing.com/ck/")
        && let Some((_, u)) = form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == "u")
        && let Some(coded) = u.strip_prefix("a1")
        && let Some(bytes) = base64_url(coded)
        && let Ok(url) = String::from_utf8(bytes)
    {
        return url;
    }
    href.to_owned()
}

fn base64_url(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::new();
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    Some(out)
}

/// Results on DuckDuckGo's plain page: each `result__a` link and the
/// `result__snippet` after it.
pub fn ddg_hits(page: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let mut rest = page;
    while let Some(i) = rest.find("class=\"result__a\"") {
        let start = rest[..i].rfind('<').unwrap_or(i);
        let after = &rest[start..];
        let Some(tag_end) = after.find('>') else {
            break;
        };
        let tag = &after[..tag_end];
        let Some(close) = after.find("</a>") else {
            break;
        };
        let title = strip_tags(&after[tag_end + 1..close]);
        let url = attr(tag, "href")
            .map(|h| unwrap_link(&h))
            .unwrap_or_default();
        rest = &after[close..];
        let snippet = match (
            rest.find("class=\"result__snippet\""),
            rest.find("class=\"result__a\""),
        ) {
            (Some(s), next) if next.is_none_or(|n| s < n) => {
                let from = &rest[s..];
                let open = from.find('>').map(|o| o + 1).unwrap_or(0);
                let end = from
                    .find("</a>")
                    .or_else(|| from.find("</div>"))
                    .unwrap_or(from.len());
                strip_tags(&from[open..end.max(open)])
            }
            _ => String::new(),
        };
        if url.starts_with("http") && !url.contains("duckduckgo.com") && !title.is_empty() {
            out.push((title, url, snippet));
        }
        if out.len() >= MAX {
            break;
        }
    }
    out
}

fn tag_text(item: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let Some(a) = item.find(&open) else {
        return String::new();
    };
    let from = &item[a + open.len()..];
    let b = from.find(&close).unwrap_or(from.len());
    let t = from[..b]
        .trim()
        .trim_start_matches("<![CDATA[")
        .trim_end_matches("]]>");
    strip_tags(&t.replace("&lt;", "<").replace("&gt;", ">"))
}

/// News items from an RSS feed.
pub fn rss_hits(rss: &str) -> Vec<Hit> {
    rss.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let url = unwrap_link(&tag_text(item, "link"));
            url.starts_with("http").then(|| {
                (
                    tag_text(item, "title"),
                    url,
                    tag_text(item, "description").chars().take(200).collect(),
                )
            })
        })
        .collect()
}

/// Articles from Wikipedia's search API.
fn wiki_hits(json: &str) -> Vec<Hit> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    v.pointer("/query/search")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let title = r["title"].as_str()?;
            Some((
                format!("{title} - Wikipedia"),
                format!("https://en.wikipedia.org/wiki/{}", title.replace(' ', "_")),
                strip_tags(r["snippet"].as_str().unwrap_or("")),
            ))
        })
        .collect()
}

// --- the guard in front of fetch_page ------------------------------------------

/// Start the guard: an HTTPS proxy on `addr` that passes every site through
/// except the fake ones. RAIN's page reader uses it when the run sets
/// HTTPS_PROXY to the same address (see the workflow).
pub fn start_guard(addr: &str) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            std::thread::spawn(move || {
                let _ = guard(stream);
            });
        }
    });
    Ok(())
}

fn guard(stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
    }
    let mut out = stream.try_clone()?;
    let mut parts = first.split_whitespace();
    let (Some("CONNECT"), Some(target)) = (parts.next(), parts.next()) else {
        out.write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\n\r\n")?;
        return Ok(());
    };
    let host = target.rsplit_once(':').map(|(h, _)| h).unwrap_or(target);
    if super::web::site_of(&format!("https://{host}/")).is_some() {
        // The fake sites live in the phone's browser only.
        out.write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\n\r\n")?;
        return Ok(());
    }
    let upstream = match TcpStream::connect(target) {
        Ok(s) => s,
        Err(_) => {
            out.write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n")?;
            return Ok(());
        }
    };
    out.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
    let _ = upstream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let (mut up_r, mut up_w) = (upstream.try_clone()?, upstream);
    let mut down_w = stream.try_clone()?;
    // Bytes the reader already took past the headers belong upstream.
    let early = reader.buffer().to_vec();
    if !early.is_empty() {
        up_w.write_all(&early)?;
    }
    let mut down_r = reader.into_inner();
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut down_r, &mut up_w);
        let _ = up_w.shutdown(std::net::Shutdown::Write);
    });
    let _ = std::io::copy(&mut up_r, &mut down_w);
    let _ = down_w.shutdown(std::net::Shutdown::Write);
    let _ = up.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bing_results_unwrap_their_click_links() {
        let page = r##"<ol><li class="b_algo"><h2><a href="https://www.bing.com/ck/a?!&&p=x&u=a1aHR0cHM6Ly93d3cuZXhhbXBsZS5jb20vbWF0Y2g&ntb=1">India beat <strong>Australia</strong></a></h2>
            <div class="b_caption"><p class="b_lineclamp2">Kohli made 102 as India &amp; co won.</p></div></li>
            <li class="b_algo"><h2><a href="https://news.site/x">Second</a></h2><p>More.</p></li></ol>"##;
        let hits = bing_hits(page);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "India beat Australia");
        assert_eq!(hits[0].1, "https://www.example.com/match");
        assert_eq!(hits[0].2, "Kohli made 102 as India & co won.");
        assert_eq!(hits[1].1, "https://news.site/x");
    }

    #[test]
    fn a_real_page_reads_as_text_and_links_without_scripts() {
        let html = r##"<html><head><title>Score &amp; news</title>
            <style>.a{color:red}</style><script>var x = "<a href='/no'>no</a>";</script></head>
            <body><!-- hidden --><h1>India v Australia</h1>
            <p>India 287/6 <b>(50 ov)</b></p>
            <a href="/live/123">Live scorecard</a> <a href="#top">Top</a>
            <a href="//example.org/x">Other</a><a href="next.html">Next</a></body></html>"##;
        let page = read_html("https://www.cricsite.com/news/today?x=1", html);
        assert_eq!(page.title, "Score & news");
        assert_eq!(
            page.bits,
            vec![
                Bit::Text("India v Australia".into()),
                Bit::Text("India 287/6 (50 ov)".into()),
                Bit::Link(
                    "Live scorecard".into(),
                    "https://www.cricsite.com/live/123".into()
                ),
                Bit::Text("Top".into()),
                Bit::Link("Other".into(), "https://example.org/x".into()),
                Bit::Link(
                    "Next".into(),
                    "https://www.cricsite.com/news/next.html".into()
                ),
            ]
        );
    }

    #[test]
    fn shop_and_travel_asks_list_the_fake_sites() {
        let (hits, _) = results("boat airdopes 141 flipkart price");
        assert_eq!(
            hits[0].1,
            "https://www.flipkart.com/search?q=boat+airdopes+141"
        );
        let (hits, _) = results("cheapest flight hyderabad to goa 26 december");
        assert!(hits.iter().any(|h| h.1.contains("ixigo.com")));
        let (hits, _) = results("hyderabad to vijayawada bus friday night");
        assert!(hits.iter().any(|h| h.1.contains("redbus.in")));
        assert!(!hits.iter().any(|h| h.1.contains("amazon")));
        // A news ask gets no shops; offline, the fake news sites answer it.
        let (hits, from) = results("latest rbi repo rate decision");
        assert!(!hits.iter().any(|h| h.1.contains("amazon")), "{hits:?}");
        assert!(hits.iter().any(|h| h.1.contains("thehindu.com")));
        assert_eq!(from, "fake news sites");
        let (hits, _) =
            results("compare samsung s25 price on amazon flipkart croma n reliance digital");
        for store in [
            "amazon.in",
            "flipkart.com",
            "croma.com",
            "reliancedigital.in",
        ] {
            assert!(
                hits.iter().any(|h| h.1.contains(store)),
                "{store}: {hits:?}"
            );
        }
    }

    #[test]
    fn duckduckgo_and_rss_pages_read_back_as_results() {
        let page = r#"<div class="result"><h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rbi.org.in%2Fpress&amp;rut=abc">RBI <b>keeps</b> repo rate</a></h2>
            <a class="result__snippet" href="x">The MPC kept the <b>repo rate</b> at 5.5%.</a></div>
            <div class="result"><a rel="nofollow" class="result__a" href="https://news.example/rbi">Policy news</a></div>"#;
        let hits = ddg_hits(page);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "RBI keeps repo rate");
        assert_eq!(hits[0].1, "https://www.rbi.org.in/press");
        assert_eq!(hits[0].2, "The MPC kept the repo rate at 5.5%.");
        assert_eq!(hits[1].2, "");
        let rss = "<rss><channel><item><title>ISRO plans launch</title><link>http://www.bing.com/news/apiclick.aspx?ref=FexRss&amp;url=https%3a%2f%2fnews.example%2fisro&amp;c=1</link><description>Next mission in March.</description></item></channel></rss>";
        let hits = rss_hits(rss);
        assert_eq!(hits[0].1, "https://news.example/isro");
        assert_eq!(
            query_of("https://html.duckduckgo.com/html/?q=rbi+repo%20rate"),
            "rbi repo rate"
        );
    }

    #[test]
    fn the_guard_refuses_fake_sites_and_passes_the_rest_through() {
        use std::io::{Read, Write};
        // A stand-in for a real site: says hello and echoes one line.
        let site = TcpListener::bind("127.0.0.1:0").expect("bind");
        let site_addr = site.local_addr().expect("addr");
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = site.accept() {
                let mut buf = [0u8; 5];
                let _ = s.read_exact(&mut buf);
                let _ = s.write_all(&buf);
            }
        });
        let probe = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = probe.local_addr().expect("addr").to_string();
        drop(probe);
        start_guard(&addr).expect("guard");
        let ask = |line: &str| {
            let mut s = TcpStream::connect(&addr).expect("connect");
            s.write_all(format!("{line}\r\nhost: x\r\n\r\n").as_bytes())
                .expect("write");
            s
        };
        let mut refused = ask("CONNECT www.amazon.in:443 HTTP/1.1");
        let mut answer = String::new();
        refused.read_to_string(&mut answer).expect("read");
        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
        let mut through = ask(&format!("CONNECT {site_addr} HTTP/1.1"));
        let mut head = [0u8; 39];
        through.read_exact(&mut head).expect("read");
        assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"));
        through.write_all(b"hello").expect("write");
        let mut back = [0u8; 5];
        through.read_exact(&mut back).expect("read");
        assert_eq!(&back, b"hello");
    }
}
