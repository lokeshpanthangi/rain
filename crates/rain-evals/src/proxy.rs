//! A tiny local stand-in for the model's address. RAIN talks to it as it
//! would to Anthropic; it either passes each request on to the real API
//! (live runs) or answers from a script (offline runs). Either way it keeps
//! what the model did each round, server-side web searches and fetches
//! included, which the phone never sees on its own.
//!
//! The API key travels in the request's own header, straight through; it is
//! never logged or written anywhere.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::host::lock;

/// One block of what the model sent back.
#[derive(Debug, Clone)]
pub enum Block {
    Text(String),
    /// A tool the phone runs: name and input.
    Tool(String, Value),
    /// A tool Anthropic runs itself (web_search, web_fetch): name and input.
    Server(String, Value),
    /// The addresses a server-side search or fetch gave back.
    Found(Vec<String>),
}

/// One request and its answer.
#[derive(Debug, Clone)]
pub struct Round {
    pub blocks: Vec<Block>,
    pub stop: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// The system prompt's first 120 characters, to tell chat rounds from
    /// summaries and jobs.
    pub system_head: String,
    pub http_status: u16,
    pub error: Option<String>,
    /// What this round cost, worked out from its usage (uncached, cache
    /// read, cache write, output, web searches) at the model's list price.
    pub cost_usd: f64,
    usage: Usage,
}

#[derive(Debug, Clone, Copy, Default)]
struct Usage {
    fresh: u64,
    cache_read: u64,
    cache_write: u64,
    output: u64,
    searches: u64,
}

/// List price in USD for a round of `model` (per million tokens).
fn price(model: &str, u: Usage) -> f64 {
    let all_in = u.fresh + u.cache_read + u.cache_write;
    let (inp, out) = if model.contains("haiku-5-5") {
        if all_in > 100_000 {
            (0.50, 2.50)
        } else {
            (0.10, 0.50)
        }
    } else if model.contains("sonnet") {
        (2.0, 10.0)
    } else if model.contains("opus") {
        (4.0, 20.0)
    } else {
        (0.10, 0.50)
    };
    let m = 1e-6;
    u.fresh as f64 * inp * m
        + u.cache_read as f64 * inp * 0.1 * m
        + u.cache_write as f64 * inp * 1.25 * m
        + u.output as f64 * out * m
        + u.searches as f64 * 0.01
}

/// Sites the fake phone browser serves. In live runs, the model's own page
/// reader is told not to read them, so their pages come from the fake web
/// and not from the real site (which would also make the run depend on
/// whatever that site shows today).
const FAKE_SITES: &[&str] = &[
    "bookmyshow.com",
    "district.in",
    "makemytrip.com",
    "cleartrip.com",
    "ixigo.com",
    "goibibo.com",
    "skyscanner.co.in",
    "swiggy.com",
    "rapido.bike",
    "uber.com",
    "olacabs.com",
    "redbus.in",
    "abhibus.com",
    "confirmtkt.com",
    "railyatri.in",
];

fn block_fake_sites(body: &[u8]) -> Vec<u8> {
    let Ok(mut req) = serde_json::from_slice::<Value>(body) else {
        return body.to_vec();
    };
    if let Some(tools) = req.get_mut("tools").and_then(Value::as_array_mut) {
        for t in tools.iter_mut() {
            let is_fetch = t["type"]
                .as_str()
                .is_some_and(|k| k.starts_with("web_fetch"));
            if is_fetch && t.get("allowed_domains").is_none() {
                let mut list: Vec<Value> =
                    t["blocked_domains"].as_array().cloned().unwrap_or_default();
                list.extend(FAKE_SITES.iter().map(|s| json!(s)));
                t["blocked_domains"] = Value::Array(list);
            }
        }
    }
    serde_json::to_vec(&req).unwrap_or_else(|_| body.to_vec())
}

/// A scripted answer: given the request RAIN sent, what the model says.
/// What a scripted answer does with the request it gets.
pub type Answer = Box<dyn Fn(&Value) -> Vec<Block> + Send + Sync>;

/// One scripted answer. `needs_page` steps act on the page the last tool
/// call returned.
pub struct Step {
    pub run: Answer,
    pub needs_page: bool,
}

impl std::fmt::Debug for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Step")
            .field("needs_page", &self.needs_page)
            .finish_non_exhaustive()
    }
}

impl Step {
    pub fn new(run: impl Fn(&Value) -> Vec<Block> + Send + Sync + 'static) -> Self {
        Self {
            run: Box::new(run),
            needs_page: false,
        }
    }
    pub fn on_page(run: impl Fn(&Value) -> Vec<Block> + Send + Sync + 'static) -> Self {
        Self {
            run: Box::new(run),
            needs_page: true,
        }
    }
}

enum Mode {
    Live {
        upstream: String,
        agent: ureq::Agent,
    },
    Script(Mutex<std::collections::VecDeque<Step>>),
}

pub struct Proxy {
    pub base: String,
    pub rounds: Arc<Mutex<Vec<Round>>>,
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy").field("base", &self.base).finish()
    }
}

impl Proxy {
    pub fn live() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(240)))
            .build()
            .into();
        Self::start(Mode::Live {
            upstream: "https://api.anthropic.com".into(),
            agent,
        })
    }

    pub fn scripted(steps: Vec<Step>) -> Self {
        Self::start(Mode::Script(Mutex::new(steps.into())))
    }

    fn start(mode: Mode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        let base = format!("http://{}", listener.local_addr().expect("local address"));
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let mode = Arc::new(mode);
        let log = rounds.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let mode = mode.clone();
                let log = log.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &mode, &log);
                });
            }
        });
        Self { base, rounds }
    }

    pub fn rounds(&self) -> Vec<Round> {
        lock(&self.rounds).clone()
    }
}

fn serve(stream: TcpStream, mode: &Mode, log: &Mutex<Vec<Round>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_owned();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if k == "content-length" {
                length = v.trim().parse().unwrap_or(0);
            }
            headers.push((k, v.trim().to_owned()));
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let system_head: String = match &request["system"] {
        Value::String(s) => s.chars().take(120).collect(),
        Value::Array(parts) => parts
            .first()
            .and_then(|p| p["text"].as_str())
            .unwrap_or("")
            .chars()
            .take(120)
            .collect(),
        _ => String::new(),
    };

    let (status, content_type, answer) = match mode {
        Mode::Live { upstream, agent } => {
            let mut builder = agent.post(format!("{upstream}{path}"));
            for (k, v) in &headers {
                if [
                    "x-api-key",
                    "anthropic-version",
                    "anthropic-beta",
                    "content-type",
                    "accept",
                ]
                .contains(&k.as_str())
                {
                    builder = builder.header(k.as_str(), v.as_str());
                }
            }
            let body = block_fake_sites(&body);
            match builder.send(&body[..]) {
                Ok(response) => {
                    let status = response.status().as_u16();
                    let ct = response
                        .headers()
                        .get("content-type")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("text/event-stream")
                        .to_owned();
                    let mut text = String::new();
                    let _ = response.into_body().into_reader().read_to_string(&mut text);
                    (status, ct, text)
                }
                Err(e) => (
                    502,
                    "application/json".into(),
                    json!({"type":"error","error":{"type":"api_error","message":format!("eval proxy: {e}")}})
                        .to_string(),
                ),
            }
        }
        Mode::Script(steps) => {
            if std::env::var_os("MIRA_EVALS_DEBUG").is_some() {
                eprintln!("--- last tool result ---\n{}", last_tool_result(&request));
            }
            // A step that doesn't see a page reads it first and runs again
            // on the next call, as a model would after a hand-off.
            // RAIN's review call gets a reviewer's answer, not the next
            // step: done, unless the draft ends on an offer.
            let review = system_head
                .starts_with("You check an assistant's work")
                .then(|| {
                    let sent = request["messages"].to_string().to_lowercase();
                    if ["shall i", "want me to", "should i"]
                        .iter()
                        .any(|w| sent.contains(w))
                    {
                        "NOT DONE: do it now instead of offering to."
                    } else {
                        "DONE"
                    }
                });
            let page = last_tool_result(&request);
            let mut queue = lock(steps);
            if let Some(line) = review {
                drop(queue);
                (
                    200,
                    "text/event-stream".into(),
                    sse(&[Block::Text(line.into())]),
                )
            } else {
                let blocks = match queue.pop_front() {
                    Some(step) => {
                        let wants_page = step.needs_page && !page.contains("Address: ");
                        let blocks = if wants_page {
                            vec![Block::Tool("browser_read".into(), json!({}))]
                        } else {
                            (step.run)(&request)
                        };
                        if wants_page {
                            queue.push_front(step);
                        }
                        blocks
                    }
                    None => vec![Block::Text("(script ran out)".into())],
                };
                drop(queue);
                (200, "text/event-stream".into(), sse(&blocks))
            }
        }
    };

    let mut round = if (200..300).contains(&status) && content_type.contains("event-stream") {
        parse_sse(&answer)
    } else {
        Round {
            blocks: Vec::new(),
            stop: "error".into(),
            input_tokens: 0,
            output_tokens: 0,
            system_head: String::new(),
            http_status: status,
            error: Some(answer.chars().take(400).collect()),
            cost_usd: 0.0,
            usage: Usage::default(),
        }
    };
    round.cost_usd = price(request["model"].as_str().unwrap_or(""), round.usage);
    round.http_status = status;
    round.system_head = system_head;
    lock(log).push(round);

    let reason = match status {
        200 => "OK",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let mut out = stream;
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nconnection: close\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\n\r\n",
        answer.len()
    );
    out.write_all(head.as_bytes())?;
    out.write_all(answer.as_bytes())?;
    out.flush()
}

/// What an Anthropic stream said, block by block.
pub fn parse_sse(text: &str) -> Round {
    let mut blocks: Vec<(String, String, String, String)> = Vec::new(); // kind, name, text, json
    let mut stop = String::new();
    let (mut input_tokens, mut output_tokens) = (0, 0);
    let mut usage = Usage::default();
    for line in text.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(ev) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        let index = ev["index"].as_u64().unwrap_or(0) as usize;
        match ev["type"].as_str().unwrap_or("") {
            "message_start" => {
                let n = |k: &str| {
                    ev.pointer(&format!("/message/usage/{k}"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                };
                usage.fresh += n("input_tokens");
                usage.cache_read += n("cache_read_input_tokens");
                usage.cache_write += n("cache_creation_input_tokens");
                input_tokens += ev
                    .pointer("/message/usage/input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                input_tokens += ev
                    .pointer("/message/usage/cache_read_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
            }
            "content_block_start" => {
                let b = &ev["content_block"];
                while blocks.len() <= index {
                    blocks.push(Default::default());
                }
                let kind = b["type"].as_str().unwrap_or("").to_owned();
                let mut start_json = String::new();
                if kind == "web_search_tool_result" || kind == "web_fetch_tool_result" {
                    start_json = b["content"].to_string();
                }
                blocks[index] = (
                    kind,
                    b["name"].as_str().unwrap_or("").to_owned(),
                    b["text"].as_str().unwrap_or("").to_owned(),
                    start_json,
                );
            }
            "content_block_delta" => {
                while blocks.len() <= index {
                    blocks.push(("text".into(), String::new(), String::new(), String::new()));
                }
                let d = &ev["delta"];
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => blocks[index].2.push_str(d["text"].as_str().unwrap_or("")),
                    "input_json_delta" => blocks[index]
                        .3
                        .push_str(d["partial_json"].as_str().unwrap_or("")),
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(r) = ev.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    stop = r.to_owned();
                }
                let out = ev
                    .pointer("/usage/output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                output_tokens += out;
                usage.output += out;
                usage.searches += ev
                    .pointer("/usage/server_tool_use/web_search_requests")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
            }
            _ => {}
        }
    }
    let blocks = blocks
        .into_iter()
        .filter_map(|(kind, name, text, json)| {
            let input = || serde_json::from_str(&json).unwrap_or(json!({}));
            match kind.as_str() {
                "text" if !text.is_empty() => Some(Block::Text(text)),
                "tool_use" => Some(Block::Tool(name, input())),
                "server_tool_use" => Some(Block::Server(name, input())),
                "web_search_tool_result" | "web_fetch_tool_result" => {
                    Some(Block::Found(urls_in(&json)))
                }
                _ => None,
            }
        })
        .collect();
    Round {
        blocks,
        stop,
        input_tokens,
        output_tokens,
        system_head: String::new(),
        http_status: 200,
        error: None,
        cost_usd: 0.0,
        usage,
    }
}

/// Every "url" value in a JSON text.
fn urls_in(json: &str) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(u) = m.get("url").and_then(Value::as_str) {
                    out.push(u.to_owned());
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<Value>(json) {
        walk(&v, &mut out);
    }
    out
}

/// An Anthropic stream that says `blocks`.
pub fn sse(blocks: &[Block]) -> String {
    let mut events = vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":1200,"output_tokens":1}}}),
    ];
    let mut tool = false;
    for (i, b) in blocks.iter().enumerate() {
        match b {
            Block::Text(t) => {
                events.push(json!({"type":"content_block_start","index":i,"content_block":{"type":"text","text":""}}));
                events.push(json!({"type":"content_block_delta","index":i,"delta":{"type":"text_delta","text":t}}));
            }
            Block::Tool(name, input) => {
                tool = true;
                events.push(json!({"type":"content_block_start","index":i,"content_block":{"type":"tool_use","id":format!("toolu_{i}"),"name":name,"input":{}}}));
                events.push(json!({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":input.to_string()}}));
            }
            Block::Server(name, input) => {
                events.push(json!({"type":"content_block_start","index":i,"content_block":{"type":"server_tool_use","id":format!("srvtoolu_{i}"),"name":name,"input":{}}}));
                events.push(json!({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":input.to_string()}}));
            }
            Block::Found(urls) => {
                let content: Vec<Value> = urls
                    .iter()
                    .map(|u| json!({"type":"web_search_result","url":u,"title":u,"encrypted_content":"x"}))
                    .collect();
                events.push(json!({"type":"content_block_start","index":i,"content_block":{"type":"web_search_tool_result","tool_use_id":format!("srvtoolu_{}", i.saturating_sub(1)),"content":content}}));
            }
        }
        events.push(json!({"type":"content_block_stop","index":i}));
    }
    events.push(json!({"type":"message_delta","delta":{"stop_reason": if tool {"tool_use"} else {"end_turn"}},"usage":{"output_tokens":80}}));
    events.push(json!({"type":"message_stop"}));
    events
        .iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap_or("")))
        .collect()
}

/// The text of the newest tool result in a request: the page a scripted
/// model "reads" before its next step.
pub fn last_tool_result(request: &Value) -> String {
    let Some(messages) = request["messages"].as_array() else {
        return String::new();
    };
    for m in messages.iter().rev() {
        if let Some(parts) = m["content"].as_array() {
            for p in parts.iter().rev() {
                if p["type"] == "tool_result" {
                    return match &p["content"] {
                        Value::String(s) => s.clone(),
                        Value::Array(a) => a
                            .iter()
                            .filter_map(|x| x["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                }
            }
        }
    }
    String::new()
}

/// The ref of the first control whose line holds `words`, like "e4".
pub fn ref_of(page: &str, words: &str) -> String {
    page.lines()
        .map(str::trim_start)
        .find(|l| l.starts_with("[e") && l.contains(words))
        .and_then(|l| l.strip_prefix('['))
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("e1")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_read_back_as_the_blocks_they_carry() {
        let blocks = vec![
            Block::Text("Looking".into()),
            Block::Server("web_search".into(), json!({"query":"tea"})),
            Block::Tool(
                "browser_open".into(),
                json!({"url":"https://www.amazon.in/"}),
            ),
        ];
        let round = parse_sse(&sse(&blocks));
        assert_eq!(round.stop, "tool_use");
        assert_eq!(round.blocks.len(), 3);
        assert!(
            matches!(&round.blocks[1], Block::Server(n, v) if n == "web_search" && v["query"] == "tea")
        );
    }
}
