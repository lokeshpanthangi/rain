//! Calling a model: the cloud providers over blocking HTTP, a built-in echo
//! for trying the app with no model at all, and prices for the defaults.
//!
//! The request and reply formats come from `rain-llm`; this file only moves
//! bytes. Each call runs on the caller's thread, streams the reply through
//! `on_text`, and stops between chunks as soon as `on_text` returns false.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use rain_llm::sse::{EventDecoder, SseParser};
use rain_llm::{
    Delta, LlmError, Price, PriceTable, Request, StopReason, ToolCall, Usage, anthropic, openai,
};
use serde_json::Value;

/// What came back from one call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reply {
    pub text: String,
    pub usage: Usage,
    pub stop: StopReason,
    /// True when the reply was stopped early on the person's word.
    pub cancelled: bool,
    /// Tools the model asked to run, in order.
    pub tool_calls: Vec<ToolCall>,
    /// The provider's own content blocks, to send back unchanged next round.
    pub raw: Option<Value>,
}

impl Reply {
    pub(crate) fn new(text: String, usage: Usage, stop: StopReason, cancelled: bool) -> Self {
        Self {
            text,
            usage,
            stop,
            cancelled,
            tool_calls: Vec::new(),
            raw: None,
        }
    }
}

/// How to reach one HTTP model.
#[derive(Debug, Clone)]
pub(crate) enum Wire {
    Anthropic {
        base_url: String,
        key: String,
    },
    OpenAi {
        base_url: String,
        key: Option<String>,
    },
}

/// One shared HTTP agent: connection reuse saves a TLS handshake per message.
pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // Read error bodies ourselves so the provider's message reaches the person.
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(120)))
        .user_agent(concat!("RAIN/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Stream one request to an HTTP model. When the phone's connection drops
/// before any of the reply arrived (a switch from Wi-Fi to mobile data, a
/// moment with no network), try again twice, after a short wait.
pub(crate) fn call(
    agent: &ureq::Agent,
    wire: &Wire,
    request: &Request,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<Reply, LlmError> {
    let mut attempt = 0;
    loop {
        let mut heard = false;
        let mut relay = |piece: &str| {
            heard = true;
            on_text(piece)
        };
        match call_once(agent, wire, request, &mut relay) {
            Err(err) if !heard && attempt < 2 && dropped(&err) => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(1500 * attempt));
            }
            other => return other,
        }
    }
}

/// A connection that broke or never formed, as opposed to an answer.
fn dropped(err: &LlmError) -> bool {
    matches!(err, LlmError::Network(_) | LlmError::StreamCut)
}

fn call_once(
    agent: &ureq::Agent,
    wire: &Wire,
    request: &Request,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<Reply, LlmError> {
    match wire {
        Wire::Anthropic { base_url, key } => {
            let url = join(base_url, "v1/messages");
            let mut builder = agent
                .post(&url)
                .header("x-api-key", key)
                .header("anthropic-version", anthropic::API_VERSION);
            if anthropic::supports_fallbacks(&request.model) {
                builder = builder.header("anthropic-beta", anthropic::FALLBACK_BETA);
            }
            let body = anthropic::body(request, true);
            let mut decoder = anthropic::Decoder::default();
            stream(builder, &body, &mut decoder, anthropic::error_text, on_text)
        }
        Wire::OpenAi { base_url, key } => {
            let url = join(base_url, "chat/completions");
            let mut builder = agent.post(&url);
            if let Some(key) = key {
                builder = builder.header("authorization", &format!("Bearer {key}"));
            }
            let mut body = openai::body(request, true, openai::max_tokens_field(base_url));
            body["stream_options"] = serde_json::json!({ "include_usage": true });
            let mut decoder = openai::Decoder::default();
            stream(builder, &body, &mut decoder, openai::error_text, on_text)
        }
    }
}

fn join(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path)
}

fn stream(
    builder: ureq::RequestBuilder<ureq::typestate::WithBody>,
    body: &Value,
    decoder: &mut dyn EventDecoder,
    error_text: fn(&Value) -> Option<String>,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<Reply, LlmError> {
    // Compact JSON: ureq's own JSON helper pretty-prints, which wastes bytes
    // on every call over a phone connection.
    let bytes = serde_json::to_vec(body).map_err(|e| LlmError::Decode(e.to_string()))?;
    let response = builder
        .header("accept", "text/event-stream")
        .header("content-type", "application/json")
        .send(&bytes[..])
        .map_err(from_ureq)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let mut raw = String::new();
        let _ = response
            .into_body()
            .into_reader()
            .take(64 * 1024)
            .read_to_string(&mut raw);
        let message = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|json| error_text(&json))
            .unwrap_or_else(|| raw.chars().take(300).collect());
        return Err(LlmError::from_status(status, retry_after, message));
    }

    let mut reader = response.into_body().into_reader();
    let mut parser = SseParser::new();
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let mut raw = None;
    let mut buf = [0u8; 8 * 1024];
    loop {
        let read = reader
            .read(&mut buf)
            .map_err(|e| LlmError::Network(e.to_string()))?;
        if read == 0 {
            return Err(LlmError::StreamCut);
        }
        for event in parser.push(&buf[..read]) {
            for delta in decoder.decode(event)? {
                match delta {
                    Delta::Text(piece) => {
                        text.push_str(&piece);
                        if !on_text(&piece) {
                            // Dropping the reader closes the connection, which
                            // tells the provider to stop generating.
                            return Ok(Reply::new(
                                text,
                                Usage::default(),
                                StopReason::Other("cancelled".into()),
                                true,
                            ));
                        }
                    }
                    Delta::ToolCall(call) => tool_calls.push(call),
                    Delta::Raw(blocks) => raw = Some(blocks),
                    Delta::Finished { usage, stop } => {
                        return Ok(Reply {
                            text,
                            usage,
                            stop,
                            cancelled: false,
                            tool_calls,
                            raw,
                        });
                    }
                }
            }
        }
    }
}

fn from_ureq(err: ureq::Error) -> LlmError {
    match err {
        ureq::Error::Timeout(_) => LlmError::Timeout,
        other => LlmError::Network(other.to_string()),
    }
}

/// The built-in echo: says the message back, word by word, so the app works
/// before any model is set up.
pub(crate) fn echo(message: &str, on_text: &mut dyn FnMut(&str) -> bool) -> Reply {
    let mut text = String::new();
    let full = format!("You said: {message}");
    let mut cancelled = false;
    for (i, word) in full.split(' ').enumerate() {
        let piece = if i == 0 {
            word.to_owned()
        } else {
            format!(" {word}")
        };
        text.push_str(&piece);
        if !on_text(&piece) {
            cancelled = true;
            break;
        }
    }
    Reply::new(text, Usage::default(), StopReason::EndTurn, cancelled)
}

/// Prices for the models RAIN suggests, in US dollars per million tokens.
/// Calls to any other model are recorded with no cost.
pub(crate) fn prices() -> PriceTable {
    let mut table = BTreeMap::new();
    let mut add = |model: &str, input: f64, cached: Option<f64>, output: f64| {
        table.insert(
            model.to_owned(),
            Price {
                input,
                cached_input: cached,
                cache_write: None,
                output,
            },
        );
    };
    add("claude-haiku-5-5", 0.10, None, 0.50);
    add("claude-sonnet-5-5", 2.00, Some(0.10), 10.00);
    add("claude-opus-5-5", 4.00, Some(0.20), 20.00);
    PriceTable::new(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_streams_word_by_word_and_stops_when_asked() {
        let mut pieces = Vec::new();
        let reply = echo("hello there", &mut |p| {
            pieces.push(p.to_owned());
            true
        });
        assert_eq!(reply.text, "You said: hello there");
        assert_eq!(pieces, ["You", " said:", " hello", " there"]);
        assert!(!reply.cancelled);

        let mut seen = 0;
        let reply = echo("hello there", &mut |_| {
            seen += 1;
            seen < 2
        });
        assert_eq!(reply.text, "You said:");
        assert!(reply.cancelled);
    }

    #[test]
    fn default_models_have_prices() {
        let table = prices();
        let usage = Usage {
            input: 1_000_000,
            output: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(
            table.cost_micro_usd("claude-haiku-5-5", &usage),
            Some(600_000)
        );
        assert_eq!(table.cost_micro_usd("some-other-model", &usage), None);
    }
}
