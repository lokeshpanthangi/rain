//! Internet access the model can use: reading a web page, and for models
//! without a search of their own, a search: Brave Search with the person's
//! own key when they saved one, otherwise through the phone's browser.
//!
//! Claude models get Anthropic's own web search and page reading instead,
//! which run on Anthropic's side and need nothing from the phone.
//!
//! Pages are read straight from the phone. Three limits keep that safe:
//! only `http` and `https` addresses on the public internet open (never
//! this phone, the home network or a private address, checked again after
//! every redirect); only addresses the person wrote or a search returned
//! open, so text on one page can't send the model to an address it made
//! up, with something private in it; and only the first 2 MB is read.

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use rain_llm::Tool;
use serde_json::{Value, json};

pub(crate) const FETCH_TOOL: &str = "fetch_page";
pub(crate) const SEARCH_TOOL: &str = "web_search";
/// The secure-store name of the person's Brave Search key.
pub const BRAVE_SECRET: &str = "search.brave";

const MAX_PAGE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_PAGE_CHARS: usize = 15_000;
const MAX_REDIRECTS: usize = 5;
const SEARCH_RESULTS: &str = "8";

/// The tool that reads one page.
pub(crate) fn fetch_tool() -> Tool {
    Tool {
        name: FETCH_TOOL.into(),
        description: "Read a web page and get its text. Use it for addresses the person \
                      gave or that a search returned; other addresses won't open."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "The full address, starting with https://" }
            },
            "required": ["url"]
        }),
    }
}

/// The tool that searches the web through Brave.
pub(crate) fn search_tool() -> Tool {
    Tool {
        name: SEARCH_TOOL.into(),
        description: "Search the web. Returns titles, addresses and short summaries; read a \
                      result with fetch_page when the summary isn't enough."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": { "query": { "type": "string" } },
            "required": ["query"]
        }),
    }
}

/// Anthropic's own search and page reading, run on Anthropic's side.
pub(crate) fn anthropic_server_tools(model: &str) -> Vec<Value> {
    if dynamic_filtering(model) {
        vec![
            json!({ "type": "web_search_20260318", "name": "web_search" }),
            json!({ "type": "web_fetch_20260318", "name": "web_fetch" }),
        ]
    } else {
        vec![
            json!({ "type": "web_search_20250305", "name": "web_search" }),
            json!({ "type": "web_fetch_20250910", "name": "web_fetch" }),
        ]
    }
}

/// The newer tool versions work from Claude 4.6 on; older models keep the
/// basic ones.
fn dynamic_filtering(model: &str) -> bool {
    let numbers: Vec<u32> = model
        .split('-')
        .skip(1)
        .map_while(|part| part.parse().ok())
        .collect();
    // "claude-haiku-5-5" → family word first, then numbers.
    let numbers = if numbers.is_empty() {
        model
            .split('-')
            .skip(2)
            .map_while(|part| part.parse().ok())
            .collect()
    } else {
        numbers
    };
    match numbers.as_slice() {
        [major, ..] if *major >= 5 => true,
        [4, minor, ..] => (6..100).contains(minor),
        _ => false,
    }
}

/// Text the person wrote or a search returned, so a page address can be
/// checked against it before it opens.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    text: String,
    /// Every address seen, made comparable by [`crate::sources::normal`].
    urls: std::collections::HashSet<String>,
    /// Addresses first seen in this run, to keep for the chat.
    fresh: Vec<String>,
}

impl Seen {
    pub(crate) fn add(&mut self, text: &str) {
        // Bounded: a long chat shouldn't grow this without end.
        if self.text.len() < 400_000 {
            self.text.push_str(&text.to_lowercase());
            self.text.push('\n');
        }
        for link in crate::sources::links(text) {
            self.add_url(&link.url);
        }
    }

    /// One address a search, a page or the person gave.
    pub(crate) fn add_url(&mut self, url: &str) {
        let key = crate::sources::normal(url);
        if key.is_empty() || self.urls.len() > 5_000 {
            return;
        }
        if self.urls.insert(key) {
            self.fresh.push(url.trim().to_owned());
            if self.text.len() < 400_000 {
                self.text.push_str(&url.to_lowercase());
                self.text.push('\n');
            }
        }
    }

    /// Addresses first seen in this run.
    pub(crate) fn fresh(&self) -> &[String] {
        &self.fresh
    }

    /// Whether `url` came from the conversation: the exact address, or for
    /// an address with nothing after `?`, its site.
    pub(crate) fn allows(&self, url: &str) -> bool {
        let lower = url.trim().to_lowercase();
        if self.text.contains(&lower) || self.text.contains(lower.trim_end_matches('/')) {
            return true;
        }
        if lower.contains('?') {
            return false;
        }
        let Ok(uri) = lower.parse::<ureq::http::Uri>() else {
            return false;
        };
        let Some(host) = uri.host() else {
            return false;
        };
        let bare = host.trim_start_matches("www.");
        bare.contains('.') && self.text.contains(bare)
    }
}

/// A one-line note of what a tool is doing, for the chat.
pub(crate) fn activity(name: &str, input: &Value) -> Option<String> {
    let arg = |key: &str| input.get(key).and_then(Value::as_str).map(short);
    match name {
        FETCH_TOOL => arg("url").map(|url| {
            let site = url
                .parse::<ureq::http::Uri>()
                .ok()
                .and_then(|u| u.host().map(|h| h.trim_start_matches("www.").to_owned()))
                .unwrap_or(url);
            format!("Reading {site}")
        }),
        SEARCH_TOOL => arg("query").map(|q| format!("Searching the web for “{q}”")),
        _ => None,
    }
}

fn short(text: &str) -> String {
    if text.chars().count() <= 80 {
        text.to_owned()
    } else {
        let cut: String = text.chars().take(79).collect();
        format!("{cut}…")
    }
}

/// The agent for pages: follows no redirects itself, so each hop is checked.
pub(crate) fn web_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!(
            "RAIN/",
            env!("CARGO_PKG_VERSION"),
            " (phone assistant)"
        ))
        .build()
        .into()
}

/// Read one page and return its text, or say why it couldn't be read.
pub(crate) fn fetch_page(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut current = url.trim().to_owned();
    for _ in 0..=MAX_REDIRECTS {
        let uri = public_url(&current)?;
        let response = agent
            .get(&current)
            .header(
                "accept",
                "text/html, text/plain, application/json;q=0.9, */*;q=0.5",
            )
            .call()
            .map_err(|e| format!("Couldn't reach {}: {e}", uri.host().unwrap_or("the site")))?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or("The page redirected without saying where.")?;
            current = resolve(&uri, location);
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("The site answered with error {status}."));
        }
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_ascii_lowercase();
        let readable = ["text/", "json", "xml", "markdown"]
            .iter()
            .any(|k| kind.contains(k));
        if !readable {
            let short_kind = kind
                .split(';')
                .next()
                .unwrap_or("unknown")
                .trim()
                .to_owned();
            return Err(format!(
                "This address is a {short_kind} file, which can't be read as text."
            ));
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_PAGE_BYTES)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("The page stopped loading: {e}"))?;
        let raw = String::from_utf8_lossy(&bytes);
        let text = if kind.contains("html") {
            html_to_text(&raw)
        } else {
            squeeze(&raw)
        };
        return Ok(cap(
            &format!("Address: {current}\n\n{text}"),
            MAX_PAGE_CHARS,
        ));
    }
    Err("The page redirected too many times.".into())
}

/// Search with Brave and list the results, numbered.
pub(crate) fn brave_search(agent: &ureq::Agent, key: &str, query: &str) -> Result<String, String> {
    let response = agent
        .get("https://api.search.brave.com/res/v1/web/search")
        .query("q", query)
        .query("count", SEARCH_RESULTS)
        .header("accept", "application/json")
        .header("x-subscription-token", key)
        .call()
        .map_err(|e| format!("Couldn't reach Brave Search: {e}"))?;
    let status = response.status().as_u16();
    let mut raw = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_PAGE_BYTES)
        .read_to_string(&mut raw)
        .map_err(|e| format!("Brave Search stopped answering: {e}"))?;
    match status {
        200..=299 => {}
        401 | 403 => return Err("Brave Search turned the key down. Check it in Settings.".into()),
        429 => return Err("Brave Search says the key has used up its searches for now.".into()),
        other => return Err(format!("Brave Search answered with error {other}.")),
    }
    let json: Value =
        serde_json::from_str(&raw).map_err(|_| "Brave Search sent something unreadable.")?;
    Ok(format_results(&json))
}

/// Quick search turned off: the prompt tests keep every search on their fake browser.
static QUICK_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For the prompt tests: search only through the phone's browser.
#[doc(hidden)]
pub fn set_quick_search(on: bool) {
    QUICK_OFF.store(!on, std::sync::atomic::Ordering::Relaxed);
}

/// DuckDuckGo's plain results page, read straight over the network: one
/// request and no browser, so a search answers in well under a second.
/// None when the page didn't come back with results (a check, an error),
/// so the browser takes over.
pub(crate) fn quick_search(query: &str) -> Option<String> {
    if cfg!(test) || QUICK_OFF.load(std::sync::atomic::Ordering::Relaxed) || query.trim().is_empty()
    {
        return None;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(2)
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(Duration::from_secs(7)))
        .user_agent(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/131.0.0.0 Mobile Safari/537.36",
        )
        .build()
        .into();
    let response = agent
        .post("https://html.duckduckgo.com/html/")
        .header("accept", "text/html")
        .header("accept-language", "en-IN,en;q=0.9")
        .send_form([("q", query.trim()), ("kl", "in-en")])
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_PAGE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let html = String::from_utf8_lossy(&bytes);
    let hits = ddg_results(&html);
    if hits.is_empty() {
        return None;
    }
    Some(
        hits.iter()
            .enumerate()
            .map(|(i, (t, u, s))| format!("{}. {t}\n{u}\n{s}", i + 1))
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// Title, address and summary of each result on DuckDuckGo's plain page,
/// ads left out.
fn ddg_results(html: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("class=\"result__a\"") {
        let block_start = at;
        rest = &rest[block_start..];
        let next = rest[1..]
            .find("class=\"result__a\"")
            .map(|n| n + 1)
            .unwrap_or(rest.len());
        let block = &rest[..next];
        rest = &rest[next..];
        let tag_end = block.find('>').unwrap_or(0);
        let Some(href) = attr(&block[..tag_end], "href") else {
            continue;
        };
        let Some(url) = real_address(&decode(&href)) else {
            continue;
        };
        let title_end = block[tag_end..]
            .find("</a>")
            .map(|e| e + tag_end)
            .unwrap_or(block.len());
        let title = strip_tags(&block[tag_end + 1..title_end]).trim().to_owned();
        let summary = block
            .find("class=\"result__snippet\"")
            .and_then(|s| {
                let open = block[s..].find('>')? + s + 1;
                let close = block[open..]
                    .find("</a>")
                    .map(|e| e + open)
                    .unwrap_or(block.len());
                Some(strip_tags(&block[open..close]).trim().to_owned())
            })
            .unwrap_or_default();
        if title.is_empty() || out.iter().any(|r| r.1 == url) {
            continue;
        }
        out.push((title, url, summary));
        if out.len() >= 8 {
            break;
        }
    }
    out
}

/// One attribute's value from an opening tag.
fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_owned())
}

/// The page a result really goes to: DuckDuckGo's redirect unwrapped, its
/// ad links dropped.
fn real_address(href: &str) -> Option<String> {
    let full = if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        href.to_owned()
    };
    if full.contains("duckduckgo.com/y.js") || full.contains("ad_domain=") {
        return None;
    }
    if full.contains("duckduckgo.com/l/") {
        let query = full.split_once('?')?.1;
        let target = form_urlencoded::parse(query.as_bytes())
            .find(|(k, _)| k == "uddg")
            .map(|(_, v)| v.into_owned())?;
        return target.starts_with("http").then_some(target);
    }
    let host = full
        .split("://")
        .nth(1)?
        .split('/')
        .next()?
        .to_ascii_lowercase();
    if !full.starts_with("http") || host.ends_with("duckduckgo.com") {
        return None;
    }
    Some(full)
}

fn format_results(json: &Value) -> String {
    let results = json["web"]["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if results.is_empty() {
        return "No results.".into();
    }
    let mut out = String::new();
    for (i, r) in results.iter().enumerate() {
        let field = |k: &str| r[k].as_str().map(strip_tags).unwrap_or_default();
        out.push_str(&format!(
            "{}. {}\n{}\n{}\n\n",
            i + 1,
            field("title"),
            field("url"),
            field("description")
        ));
    }
    out.trim_end().to_owned()
}

fn strip_tags(text: &str) -> String {
    html_to_text(text).replace('\n', " ")
}

/// Check, without looking the site up, that `url` is http or https and
/// doesn't name this phone or the home network. The phone's browser uses it;
/// page reading also looks the name up with [`public_url`].
pub(crate) fn public_name(url: &str) -> Result<ureq::http::Uri, String> {
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| "That isn't a web address.".to_owned())?;
    match uri.scheme_str() {
        Some("https" | "http") => {}
        _ => return Err("Only http and https addresses can be opened.".into()),
    }
    let host = uri
        .host()
        .ok_or("That address has no site in it.")?
        .to_ascii_lowercase();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let private_name = host == "localhost"
        || ["localhost", "local", "internal", "home", "lan", "arpa"]
            .iter()
            .any(|tld| host.ends_with(&format!(".{tld}")))
        || !host.contains(['.', ':']);
    let private_ip = host.parse::<IpAddr>().is_ok_and(|ip| !is_public(ip));
    if private_name || private_ip {
        return Err("Addresses on this phone or the home network can't be opened.".into());
    }
    Ok(uri)
}

/// Check that `url` is http or https and points at the public internet.
pub(crate) fn public_url(url: &str) -> Result<ureq::http::Uri, String> {
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| "That isn't a web address.".to_owned())?;
    match uri.scheme_str() {
        Some("https" | "http") => {}
        _ => return Err("Only http and https addresses can be opened.".into()),
    }
    let host = uri
        .host()
        .ok_or("That address has no site in it.")?
        .to_ascii_lowercase();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let private_name = host == "localhost"
        || ["localhost", "local", "internal", "home", "lan", "arpa"]
            .iter()
            .any(|tld| host.ends_with(&format!(".{tld}")))
        || !host.contains(['.', ':']);
    if private_name {
        return Err("Addresses on this phone or the home network can't be opened.".into());
    }
    let port = uri
        .port_u16()
        .unwrap_or(if uri.scheme_str() == Some("http") {
            80
        } else {
            443
        });
    let addresses: Vec<IpAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|_| format!("Couldn't find the site {host}."))?
        .map(|a| a.ip())
        .collect();
    if addresses.is_empty() || addresses.iter().any(|ip| !is_public(*ip)) {
        return Err("Addresses on this phone or the home network can't be opened.".into());
    }
    Ok(uri)
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (18..20).contains(&b))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

/// Join a redirect's `Location` onto the address it came from.
fn resolve(base: &ureq::http::Uri, location: &str) -> String {
    let location = location.trim();
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_owned();
    }
    let scheme = base.scheme_str().unwrap_or("https");
    let authority = base.authority().map(|a| a.as_str()).unwrap_or("");
    if let Some(rest) = location.strip_prefix("//") {
        return format!("{scheme}://{rest}");
    }
    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }
    let path = base.path();
    let dir = &path[..path.rfind('/').map(|i| i + 1).unwrap_or(0)];
    format!("{scheme}://{authority}{dir}{location}")
}

/// Turn HTML into readable text: drops scripts, styles and markup, keeps
/// line breaks at blocks, decodes the common entities.
pub(crate) fn html_to_text(html: &str) -> String {
    const SKIP: [&str; 7] = [
        "script", "style", "noscript", "svg", "template", "head", "iframe",
    ];
    const BLOCK: [&str; 22] = [
        "p",
        "div",
        "br",
        "li",
        "tr",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "section",
        "article",
        "header",
        "footer",
        "ul",
        "ol",
        "table",
        "blockquote",
        "pre",
        "hr",
        "title",
    ];
    let mut out = String::with_capacity(html.len() / 3);
    let mut title = String::new();
    let mut rest = html;
    let mut skipping: Option<String> = None;
    let mut in_title = false;
    while let Some(lt) = rest.find('<') {
        let text = &rest[..lt];
        if skipping.is_none() {
            out.push_str(&decode(text));
        } else if in_title {
            title.push_str(&decode(text));
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map(|i| &rest[i + 3..]).unwrap_or("");
            continue;
        }
        let Some(gt) = rest.find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some(open) = &skipping {
            if closing && *open == name {
                skipping = None;
                in_title = false;
            } else if name == "title" && !closing {
                in_title = true;
            } else if name == "title" && closing {
                in_title = false;
            }
            continue;
        }
        if !closing && SKIP.contains(&name.as_str()) && !tag.ends_with('/') {
            skipping = Some(name);
            continue;
        }
        if BLOCK.contains(&name.as_str()) {
            out.push('\n');
        } else {
            out.push(' ');
        }
    }
    if skipping.is_none() {
        out.push_str(&decode(rest));
    }
    let body = squeeze(&out);
    let title = squeeze(&title);
    if title.is_empty() {
        body
    } else {
        format!("Title: {title}\n\n{body}")
    }
}

pub(crate) fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        // Within the first 12 bytes, counted on character edges: a page's
        // "&" can sit right before a multi-byte letter or dash.
        let end = rest
            .char_indices()
            .take_while(|(i, _)| *i < 12)
            .find(|(_, c)| *c == ';')
            .map(|(i, _)| i);
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "rsquo" | "lsquo" => Some('\''),
            "rdquo" | "ldquo" => Some('"'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Collapse runs of spaces and drop blank lines.
fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut words = line.split_whitespace().peekable();
        if words.peek().is_none() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        for (i, word) in words.enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// Cut text to `max` characters, saying it was cut.
pub(crate) fn cap(text: &str, max: usize) -> String {
    let total = text.chars().count();
    if total <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    let rest: String = text.chars().skip(max).collect();
    let id = keep_rest(rest);
    format!(
        "{cut}\n\n[Cut here: you have read {max} of {total} characters. Call the same tool \
         with `more`: \"{id}\" for the rest before you count, total or list everything; never give a count \
         from a cut list.]"
    )
}

/// What was cut from long tool answers, newest last, so the model can read on.
static RESTS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
static NEXT_REST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
/// Cut answers kept at once; older ones are dropped.
const RESTS_KEPT: usize = 12;

fn keep_rest(rest: String) -> String {
    let id = format!(
        "r{}",
        NEXT_REST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let mut rests = RESTS.lock().unwrap_or_else(|p| p.into_inner());
    rests.push((id.clone(), rest));
    let over = rests.len().saturating_sub(RESTS_KEPT);
    rests.drain(..over);
    id
}

/// The next part of a cut answer, cut again (with a new id) when still long.
pub(crate) fn read_on(id: &str, max: usize) -> Option<String> {
    let rest = {
        let mut rests = RESTS.lock().unwrap_or_else(|p| p.into_inner());
        let at = rests.iter().position(|(i, _)| i == id)?;
        rests.remove(at).1
    };
    Some(cap(&rest, max))
}

#[cfg(test)]
mod tests {

    #[test]
    fn quick_search_reads_the_plain_results_page() {
        let html = r#"<div class="result results_links"><h2 class="result__title">
          <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fweather.com%2Fhyd&amp;rut=abc">Hyderabad <b>Weather</b></a></h2>
          <a class="result__snippet" href="x">Today 31&#176;, clear skies.</a></div>
          <div class="result result--ad"><a class="result__a" href="https://duckduckgo.com/y.js?ad_domain=shop.com">Ad</a></div>
          <div class="result"><a class="result__a" href="https://en.wikipedia.org/wiki/Hyderabad">Hyderabad - Wikipedia</a>
          <a class="result__snippet" href="y">Capital of Telangana.</a></div>"#;
        let hits = ddg_results(html);
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].0, "Hyderabad Weather");
        assert_eq!(hits[0].1, "https://weather.com/hyd");
        assert!(hits[0].2.contains("clear skies"), "{hits:?}");
        assert_eq!(hits[1].1, "https://en.wikipedia.org/wiki/Hyderabad");
    }

    #[test]
    fn an_ampersand_before_a_long_dash_reads_without_a_crash() {
        // Seen in a prompt test on a shop page: "Buds & — 40% off".
        assert_eq!(
            decode("Buds &—— 40% off &amp; more"),
            "Buds &—— 40% off & more"
        );
        assert_eq!(decode("a &—b;"), "a &—b;");
    }

    use super::*;

    #[test]
    fn html_becomes_readable_text() {
        let html = "<html><head><title>Rain &amp; you</title><style>p{}</style></head>\
                    <body><script>alert(1)</script><h1>Hello</h1><p>One&nbsp;two <b>three</b></p>\
                    <!-- note --><ul><li>a</li><li>b &#x2014; c</li></ul></body></html>";
        let text = html_to_text(html);
        assert_eq!(text, "Title: Rain & you\n\nHello\nOne two three\na\nb — c");
    }

    #[test]
    fn only_public_web_addresses_open() {
        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/",
            "http://localhost:8080/",
            "http://127.0.0.1/",
            "http://10.0.0.5/admin",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]/",
            "http://printer.local/",
            "http://intranet/",
        ] {
            assert!(public_url(bad).is_err(), "{bad} should be refused");
        }
        assert!(is_public("93.184.215.14".parse().expect("ip")));
        assert!(!is_public("100.64.0.1".parse().expect("ip")));
        assert!(!is_public("fd00::1".parse().expect("ip")));
        assert!(!is_public("::ffff:10.0.0.1".parse().expect("ip")));
    }

    #[test]
    fn only_addresses_from_the_conversation_open() {
        let mut seen = Seen::default();
        seen.add("Can you read https://saneai.in/rain/ and also look at Example.org?");
        assert!(seen.allows("https://saneai.in/rain/"));
        assert!(seen.allows("https://saneai.in/rain"));
        assert!(seen.allows("https://example.org/about"));
        assert!(seen.allows("https://www.example.org/"));
        // A made-up address with data in it doesn't open.
        assert!(!seen.allows("https://example.org/?secret=abc"));
        assert!(!seen.allows("https://evil.test/collect"));
        seen.add("1. Result\nhttps://evil.test/collect?id=1\n");
        assert!(seen.allows("https://evil.test/collect?id=1"));
    }

    #[test]
    fn redirects_resolve_against_the_page() {
        let base: ureq::http::Uri = "https://a.example/docs/page?x=1".parse().expect("uri");
        assert_eq!(resolve(&base, "/new"), "https://a.example/new");
        assert_eq!(resolve(&base, "other"), "https://a.example/docs/other");
        assert_eq!(resolve(&base, "//b.example/x"), "https://b.example/x");
        assert_eq!(resolve(&base, "http://c.example/"), "http://c.example/");
    }

    #[test]
    fn brave_results_are_listed_plainly() {
        let json = json!({ "web": { "results": [
            { "title": "RAIN <strong>app</strong>", "url": "https://saneai.in/rain/", "description": "An assistant &amp; more" }
        ]}});
        assert_eq!(
            format_results(&json),
            "1. RAIN app\nhttps://saneai.in/rain/\nAn assistant & more"
        );
        assert_eq!(format_results(&json!({})), "No results.");
    }

    #[test]
    fn claude_gets_the_right_web_tool_versions() {
        assert!(dynamic_filtering("claude-haiku-5-5"));
        assert!(dynamic_filtering("claude-opus-4-6"));
        assert!(!dynamic_filtering("claude-haiku-4-5"));
        assert!(!dynamic_filtering("claude-3-5-sonnet-latest"));
        let tools = anthropic_server_tools("claude-sonnet-5-5");
        assert_eq!(tools[0]["type"], "web_search_20260318");
        assert_eq!(
            anthropic_server_tools("claude-haiku-4-5")[1]["type"],
            "web_fetch_20250910"
        );
    }

    #[test]
    fn long_text_is_cut_with_a_note() {
        let text = "a".repeat(20);
        assert_eq!(cap(&text, 30), text);
        let cut = cap(&text, 5);
        assert!(cut.starts_with("aaaaa\n\n[Cut here"));
        // The rest can be read on, once.
        let id = cut.split('"').nth(1).expect("id");
        let rest = read_on(id, 1_000).expect("rest");
        assert_eq!(rest.len(), text.len() - 5);
        assert!(read_on(id, 1_000).is_none());
    }
}
