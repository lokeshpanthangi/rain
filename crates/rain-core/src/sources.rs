//! Links and sources Mira gives must be real: an address the person typed,
//! a search returned, a page or a connection showed. A link the model wrote
//! from its own head is taken out of the reply, and a document with one
//! isn't made until the model searches.
//!
//! The check is in code, not only in the prompt: models write believable
//! addresses for news they never read.

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::tools::Seen;

/// One address in a piece of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    /// Where the whole link sits: `[label](url)` or the bare address.
    pub start: usize,
    pub end: usize,
    pub url: String,
    /// A Markdown link's words, kept when the address goes.
    pub label: Option<String>,
}

fn starts_url(rest: &str) -> Option<usize> {
    let lower: String = rest
        .chars()
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    if lower.starts_with("https://") {
        Some(8)
    } else if lower.starts_with("http://") {
        Some(7)
    } else if lower.starts_with("www.") {
        Some(4)
    } else {
        None
    }
}

/// Every address in `text`, in order.
pub(crate) fn links(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < text.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let rest = &text[i..];
        // "www." only at a word's start, so "awww.x" isn't an address.
        let word_start = i == 0 || !(bytes[i - 1] as char).is_ascii_alphanumeric();
        let Some(scheme) = starts_url(rest).filter(|_| word_start) else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let markdown = i >= 2 && &text[i - 2..i] == "](";
        // The address ends at a space, a quote or a bracket.
        let mut end = i + scheme;
        let mut depth = 0i32;
        for (off, c) in text[i + scheme..].char_indices() {
            let at = i + scheme + off;
            match c {
                c if c.is_whitespace() => break,
                '"' | '\'' | '<' | '>' | '[' | ']' | '`' | '|' => break,
                '(' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                _ => {}
            }
            end = at + c.len_utf8();
        }
        // Trailing punctuation belongs to the sentence.
        while end > i + scheme {
            let last = text[..end].chars().next_back().unwrap_or(' ');
            if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_') {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        if end <= i + scheme + 2 || !text[i + scheme..end].contains('.') {
            i = end.max(i + 1);
            continue;
        }
        let url = text[i..end].to_owned();
        let mut link = Link {
            start: i,
            end,
            url,
            label: None,
        };
        if markdown && text[end..].starts_with(')') {
            // Walk back to the label's "[".
            let before = &text[..i - 2];
            if let Some(open) = before.rfind('[') {
                link.start = open;
                link.end = end + 1;
                link.label = Some(before[open + 1..].to_owned());
            }
        }
        i = link.end;
        out.push(link);
    }
    out
}

/// The address, made comparable: no scheme, "www.", fragment, tracking
/// tags or trailing slash; lower case.
pub(crate) fn normal(url: &str) -> String {
    let lower = url.trim().to_lowercase();
    let mut s = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .to_owned();
    if let Some(hash) = s.find('#') {
        s.truncate(hash);
    }
    if let Some(q) = s.find('?') {
        let (path, query) = s.split_at(q);
        let kept: Vec<&str> = query[1..]
            .split('&')
            .filter(|kv| !kv.is_empty() && !kv.starts_with("utm_") && !kv.starts_with("fbclid"))
            .collect();
        s = if kept.is_empty() {
            path.to_owned()
        } else {
            format!("{path}?{}", kept.join("&"))
        };
    }
    s.trim_end_matches('/').to_owned()
}

/// Addresses inside a model's own content blocks that a search or fetch on
/// the provider's side returned (every "url" field), not its own words.
pub(crate) fn urls_in_raw(raw: &Value, out: &mut Vec<String>) {
    match raw {
        Value::Object(map) => {
            for (key, value) in map {
                match (key.as_str(), value) {
                    ("url" | "uri", Value::String(u)) => out.push(u.clone()),
                    // The model's own words are not a source.
                    ("text", Value::String(_)) => {}
                    _ => urls_in_raw(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| urls_in_raw(v, out)),
        _ => {}
    }
}

/// Whether a provider-side search or fetch ran in these content blocks.
pub(crate) fn searched_in_raw(raw: &Value) -> bool {
    match raw {
        Value::Object(map) => {
            let kind = map.get("type").and_then(Value::as_str).unwrap_or("");
            kind == "server_tool_use"
                || kind.ends_with("_tool_result")
                || kind == "web_search_call"
                || map.values().any(searched_in_raw)
        }
        Value::Array(items) => items.iter().any(searched_in_raw),
        _ => false,
    }
}

/// `text` with every link that wasn't really seen taken out: a Markdown
/// link keeps its words, a bare address goes. Returns the addresses taken.
pub(crate) fn clean(text: &str, seen: &Seen) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut removed = Vec::new();
    let mut at = 0;
    for link in links(text) {
        if seen.cites(&link.url) || is_schema(&link.url) {
            continue;
        }
        out.push_str(&text[at..link.start]);
        if let Some(label) = &link.label {
            // A label that is itself an address goes too.
            if links(label).is_empty() {
                out.push_str(label);
            }
        }
        removed.push(link.url.clone());
        at = link.end;
    }
    out.push_str(&text[at..]);
    if removed.is_empty() {
        return (text.to_owned(), removed);
    }
    (tidy(&out), removed)
}

/// Lines left empty or with only a bullet, "Source:" or brackets after
/// links were taken out go too.
fn tidy(text: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let t = line
            .trim()
            .trim_start_matches(['-', '*', '•'])
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start_matches(['.', ')'])
            .trim();
        let t = t.trim_matches(|c: char| "()[]<>:,;–— ".contains(c));
        let lower = t.to_lowercase();
        let empty_label = matches!(
            lower.as_str(),
            "source" | "sources" | "link" | "links" | "read more" | "more" | "via"
        );
        if (t.is_empty() || empty_label) && !line.trim().is_empty() {
            continue;
        }
        lines.push(line);
    }
    let mut out = lines.join("\n");
    while out.contains("()") {
        out = out.replace(" ()", "").replace("()", "");
    }
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Every string inside a tool's input, for checking a document's links.
pub(crate) fn strings_in(input: &Value, out: &mut String) {
    match input {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(items) => items.iter().for_each(|v| strings_in(v, out)),
        Value::Object(map) => map.values().for_each(|v| strings_in(v, out)),
        _ => {}
    }
}

/// An XML or SVG name space, not a page anyone reads.
fn is_schema(url: &str) -> bool {
    let n = normal(url);
    n.starts_with("w3.org/")
        || n.starts_with("schemas.openxmlformats.org/")
        || n.starts_with("purl.org/")
}

/// The links a document's input carries that weren't really seen.
pub(crate) fn unseen_in(input: &Value, seen: &Seen) -> Vec<String> {
    let mut text = String::new();
    strings_in(input, &mut text);
    let mut out: Vec<String> = links(&text)
        .into_iter()
        .filter(|l| !seen.cites(&l.url) && !is_schema(&l.url))
        .map(|l| l.url)
        .collect();
    out.dedup();
    out
}

/// Whether the person's words ask for sources, links or the news, which
/// should be looked up rather than written from memory.
pub(crate) fn wants_sources(asked: &str) -> bool {
    let lower = asked.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |w: &str| words.contains(&w);
    has("source")
        || has("sources")
        || has("cite")
        || has("citation")
        || has("citations")
        || has("references")
        || ((has("news") || has("headlines"))
            && !(has("routine")
                || has("remind")
                || has("reminder")
                || has("every")
                || has("daily")))
        || (has("latest") && (has("update") || has("updates")))
        || ((has("with") || has("give") || has("send") || has("add"))
            && (has("links") || has("link")))
}

/// Whether a reply says it looked something up: "I searched", "I read
/// the articles", "I checked the sources", "according to my search".
pub(crate) fn claims_looking(reply: &str) -> bool {
    let lower = reply.to_lowercase().replace('’', "'");
    const DID: &[&str] = &[
        "i searched",
        "i've searched",
        "i have searched",
        "i looked up",
        "i've looked up",
        "i looked online",
        "i browsed",
        "i read through",
        "i've read",
        "i read the",
        "i read a",
        "i read some",
        "i read several",
        "i checked the",
        "i checked a",
        "i checked several",
        "i went through",
        "i found these",
        "i found a few",
        "i found several",
        "i pulled",
        "my search",
        "from my search",
        "searching the web",
        "after searching",
        "based on my research",
        "i researched",
    ];
    const WEB: &[&str] = &[
        "source", "article", "web", "online", "news", "report", "site", "page", "coverage", "link",
        "outlet", "search", "google", "internet", "result",
    ];
    lower
        .lines()
        .any(|line| DID.iter().any(|d| line.contains(d)) && WEB.iter().any(|w| line.contains(w)))
}

/// Links this chat really saw before.
pub(crate) fn load(db: &Connection, conversation_id: &str, seen: &mut Seen) {
    let Ok(mut stmt) = db.prepare_cached(
        "SELECT url FROM link_seen WHERE conversation_id = ?1 ORDER BY at DESC LIMIT 500",
    ) else {
        return;
    };
    let Ok(rows) = stmt.query_map(params![conversation_id], |r| r.get::<_, String>(0)) else {
        return;
    };
    for url in rows.flatten() {
        seen.add_url(&url);
    }
}

/// Keep the links this run really saw, for the chat's later replies.
pub(crate) fn save(db: &Connection, conversation_id: &str, seen: &Seen, now: i64) {
    for url in seen.fresh() {
        let _ = db.execute(
            "INSERT INTO link_seen (conversation_id, url, at) VALUES (?1, ?2, ?3)
             ON CONFLICT (conversation_id, url) DO UPDATE SET at = excluded.at",
            params![conversation_id, url, now],
        );
    }
    let _ = db.execute(
        "DELETE FROM link_seen WHERE conversation_id = ?1 AND url NOT IN
           (SELECT url FROM link_seen WHERE conversation_id = ?1 ORDER BY at DESC LIMIT 500)",
        params![conversation_id],
    );
}

/// What the model is told when it skipped the search or claimed one.
pub(crate) const SEARCH_FIRST: &str = "[A check from RAIN, not from the person: they asked for \
sources or the news, and nothing was searched or opened in this reply. Search now with your \
search tool (or open the pages), then answer from what you found, with only those links. Keep \
it short. Don't mention this note.]";

pub(crate) const NO_FALSE_CLAIM: &str = "[A check from RAIN, not from the person: no search or \
page was opened in this reply, so you haven't searched or read anything. Search now if the answer \
needs it, or answer again without saying you searched, read or checked sources. Keep it short. \
Don't mention this note.]";

#[cfg(test)]
mod tests {
    use super::*;

    fn seen_with(text: &str) -> Seen {
        let mut seen = Seen::default();
        seen.add(text);
        seen
    }

    #[test]
    fn finds_bare_and_markdown_links() {
        let text = "See [TASS](https://tass.com/world/123) and https://example.org/a.html. Also www.thehawk.in/x, done";
        let found = links(text);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].label.as_deref(), Some("TASS"));
        assert_eq!(found[0].url, "https://tass.com/world/123");
        assert_eq!(found[1].url, "https://example.org/a.html");
        assert_eq!(found[2].url, "www.thehawk.in/x");
    }

    #[test]
    fn made_up_links_go_and_real_ones_stay() {
        let seen =
            seen_with("1. G20 summit ends\nhttps://www.reuters.com/world/g20-ends-2026-12-15/\n");
        let reply = "Here's the news.\n\n- [Reuters](https://reuters.com/world/g20-ends-2026-12-15) says it ended.\n- [TASS](https://tass.com/politics/2048311) says more.\n\nSources:\nhttps://ednews.net/en/news/g20\n";
        let (out, removed) = clean(reply, &seen);
        assert!(
            out.contains("https://reuters.com/world/g20-ends-2026-12-15"),
            "{out}"
        );
        assert!(!out.contains("tass.com"), "{out}");
        assert!(out.contains("TASS says more"), "{out}");
        assert!(!out.contains("ednews"), "{out}");
        assert!(!out.contains("Sources:"), "{out}");
        assert_eq!(removed.len(), 2);
    }

    #[test]
    fn a_site_the_person_named_doesnt_cover_made_up_pages_on_it() {
        let seen = seen_with("what does tass.com say about the g20?");
        assert!(seen.cites("https://tass.com"));
        assert!(!seen.cites("https://tass.com/politics/2048311"));
    }

    #[test]
    fn tracking_tags_and_slashes_dont_matter() {
        let seen = seen_with("https://example.org/story/?utm_source=x");
        assert!(seen.cites("https://www.example.org/story"));
        assert!(seen.cites("http://example.org/story/#top"));
    }

    #[test]
    fn a_document_with_made_up_links_is_caught() {
        let seen = seen_with("https://real.example/a");
        let input = serde_json::json!({
            "title": "G20 with sources",
            "sections": [{"text": "Fact one. https://real.example/a"}, {"text": "Fact two. https://fake.example/b"}]
        });
        assert_eq!(
            unseen_in(&input, &seen),
            vec!["https://fake.example/b".to_owned()]
        );
    }

    #[test]
    fn asks_for_sources_and_news_are_noticed() {
        assert!(wants_sources("Make a pdf on the G20 news with sources"));
        assert!(wants_sources("what's in the news today?"));
        assert!(wants_sources("send me links for flights"));
        assert!(!wants_sources("remind me to call mom"));
        assert!(!wants_sources("Add a routine for the morning news"));
    }

    #[test]
    fn claims_of_searching_are_noticed() {
        assert!(claims_looking("I searched the web and read four sources."));
        assert!(claims_looking(
            "I’ve read the latest coverage from Reuters."
        ));
        assert!(!claims_looking("Your day is clear. Want a walk?"));
        assert!(!claims_looking("I read your note about the trip."));
    }

    #[test]
    fn provider_search_results_count_but_its_words_dont() {
        let raw = serde_json::json!([
            {"type": "server_tool_use", "name": "web_search"},
            {"type": "web_search_tool_result", "content": [{"type": "web_search_result", "url": "https://a.example/1"}]},
            {"type": "text", "text": "See https://made.up/2"}
        ]);
        let mut urls = Vec::new();
        urls_in_raw(&raw, &mut urls);
        assert_eq!(urls, vec!["https://a.example/1".to_owned()]);
        assert!(searched_in_raw(&raw));
        assert!(!searched_in_raw(
            &serde_json::json!([{"type": "text", "text": "hi"}])
        ));
    }

    #[test]
    fn text_with_no_links_is_unchanged() {
        let seen = Seen::default();
        let text = "Your day is clear.\n[[next]]\nWant a walk?";
        assert_eq!(clean(text, &seen).0, text);
    }
}
