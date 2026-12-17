//! What Mira really looked up, kept so she never loses sight of it.
//!
//! Each reply keeps a short [`Record`] of its tool runs: the tool, what it
//! searched or opened, and the links it found. Later turns read it with the
//! reply (and after the chat is summed up), so Mira doesn't deny a search she
//! did, or claim one she didn't. Asks for sources or the news are searched
//! before they're answered.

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
        let markdown = i >= 2 && &bytes[i - 2..i] == b"](";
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

/// What the model is told when it answered an ask for sources unsearched.
pub(crate) const SEARCH_FIRST: &str = "[A check from RAIN, not from the person: they asked for \
sources or the news, and nothing was searched or opened in this reply. Search now with your \
search tool (or open the pages), then answer from what you found, with only those links. Keep \
it short. They haven't seen your answer above, so never mention, correct or apologise for it, \
and don't mention this note.]";

/// What one reply did with its tools: kept with the reply so later turns,
/// and the chat's summary, still know what was searched, opened and made.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    steps: Vec<String>,
    links: Vec<String>,
    keys: Vec<String>,
}

const MAX_STEPS: usize = 16;
const MAX_LINKS: usize = 12;

impl Record {
    /// A tool the app ran for the model.
    pub(crate) fn call(&mut self, name: &str, input: &Value, failed: bool) {
        let mut step = describe(name, input);
        if failed {
            step.push_str(" (failed)");
        }
        if !self.steps.contains(&step) && self.steps.len() < MAX_STEPS {
            self.steps.push(step);
        }
    }

    /// Searches and page reads the model's provider ran on its side, and the
    /// links they returned.
    pub(crate) fn raw(&mut self, raw: &Value) {
        self.walk(raw);
        let mut urls = Vec::new();
        urls_in_raw(raw, &mut urls);
        urls.iter().for_each(|u| self.link(u));
    }

    fn walk(&mut self, raw: &Value) {
        match raw {
            Value::Object(map) => {
                let kind = map.get("type").and_then(Value::as_str).unwrap_or("");
                if kind == "server_tool_use" {
                    let name = map.get("name").and_then(Value::as_str).unwrap_or("search");
                    let input = map.get("input").cloned().unwrap_or(Value::Null);
                    self.call(name, &input, false);
                } else if kind == "web_search_call" {
                    let action = map.get("action").cloned().unwrap_or(Value::Null);
                    self.call("web_search", &action, false);
                }
                map.values().for_each(|v| self.walk(v));
            }
            Value::Array(items) => items.iter().for_each(|v| self.walk(v)),
            _ => {}
        }
    }

    /// The links a search, page or connection gave back.
    pub(crate) fn output(&mut self, content: &str) {
        for found in links(content) {
            self.link(&found.url);
        }
    }

    fn link(&mut self, url: &str) {
        let key = normal(url);
        if key.is_empty() || self.keys.contains(&key) || self.links.len() >= MAX_LINKS {
            return;
        }
        self.keys.push(key);
        self.links.push(url.to_owned());
    }

    /// One line for history, or none when no tool ran.
    pub(crate) fn text(&self) -> Option<String> {
        if self.steps.is_empty() {
            return None;
        }
        let mut out = self.steps.join("; ");
        if !self.links.is_empty() {
            out.push_str(". Links it found or opened: ");
            out.push_str(&self.links.join(", "));
        }
        if out.chars().count() > 1_200 {
            out = out.chars().take(1_200).collect::<String>() + "…";
        }
        Some(out)
    }
}

/// A tool call in a few words: its name and what it looked for or made.
pub(crate) fn describe(name: &str, input: &Value) -> String {
    const KEYS: &[&str] = &[
        "query", "q", "url", "urls", "title", "goal", "name", "text", "to",
    ];
    let what = KEYS.iter().find_map(|k| match input.get(*k) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Some(Value::Array(a)) if !a.is_empty() => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        _ => None,
    });
    match what {
        Some(w) => {
            let w: String = w.replace(['\n', '"', ']'], " ");
            let w = if w.chars().count() > 90 {
                w.chars().take(90).collect::<String>() + "…"
            } else {
                w
            };
            format!("{name} \"{w}\"")
        }
        None => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_rupee_sign_just_before_a_link_is_fine() {
        // Crashed live 1.0.7: "₹" ends two bytes before the address.
        for text in [
            "₹ https://amzn.in/d/x",
            "₹(https://amzn.in/d/x)",
            "₹1 www.flipkart.com/x",
            "₹](https://a.in/b)",
        ] {
            let found = links(text);
            assert_eq!(found.len(), 1, "{text}");
        }
    }

    #[test]
    fn tracking_tags_and_slashes_dont_matter() {
        assert_eq!(
            normal("https://example.org/story/?utm_source=x"),
            normal("http://www.example.org/story#top")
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
    fn a_record_keeps_searches_pages_and_links() {
        let mut record = Record::default();
        record.raw(&serde_json::json!([
            {"type": "server_tool_use", "name": "web_search", "input": {"query": "G20 news this week"}},
            {"type": "web_search_tool_result", "content": [
                {"type": "web_search_result", "url": "https://tass.com/world/1"},
                {"type": "web_search_result", "url": "https://www.thehawk.in/g20"}
            ]},
            {"type": "text", "text": "See https://made.up/2"}
        ]));
        record.call(
            "make_document",
            &serde_json::json!({"kind": "pdf", "title": "G20 news"}),
            false,
        );
        record.call(
            "fetch_page",
            &serde_json::json!({"url": "https://x.example"}),
            true,
        );
        let text = record.text().expect("ran");
        assert!(
            text.starts_with("web_search \"G20 news this week\"; make_document \"G20 news\""),
            "{text}"
        );
        assert!(
            text.contains("fetch_page \"https://x.example\" (failed)"),
            "{text}"
        );
        assert!(text.contains("https://tass.com/world/1"), "{text}");
        assert!(text.contains("https://www.thehawk.in/g20"), "{text}");
        assert!(!text.contains("made.up"), "{text}");
        assert_eq!(Record::default().text(), None);
    }
}
