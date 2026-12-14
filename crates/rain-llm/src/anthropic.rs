//! The Anthropic Messages API (`POST /v1/messages`), over raw HTTP since
//! there is no official Rust SDK.

#[cfg(feature = "client")]
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::error::LlmError;
#[cfg(feature = "client")]
use crate::provider::{self, ApiKey, DeltaStream, Provider};
use crate::sse::{EventDecoder, SseEvent};
use crate::types::{Completion, Delta, Request, StopReason, Usage};

/// API version header sent with every call.
pub const API_VERSION: &str = "2026-10-21";
/// Beta that lets a declined request be re-run on a fallback model.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The public API.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// Calls Claude models.
#[cfg(feature = "client")]
#[derive(Debug, Clone)]
pub struct Anthropic {
    base_url: String,
    key: ApiKey,
    http: reqwest::Client,
}

#[cfg(feature = "client")]
impl Anthropic {
    pub fn new(base_url: impl Into<String>, key: ApiKey) -> Self {
        Self {
            base_url: base_url.into(),
            key,
            http: provider::http_client(),
        }
    }

    fn request(&self, request: &Request, stream: bool) -> reqwest::RequestBuilder {
        let mut builder = self
            .http
            .post(provider::join_url(&self.base_url, "v1/messages"))
            .header("x-api-key", self.key.expose())
            .header("anthropic-version", API_VERSION);
        if supports_fallbacks(&request.model) {
            builder = builder.header("anthropic-beta", FALLBACK_BETA);
        }
        builder.json(&body(request, stream))
    }
}

/// Models whose safety checks can decline a request and which accept
/// `fallbacks: "default"`, so a decline is answered by another model instead.
pub fn supports_fallbacks(model: &str) -> bool {
    model == "claude-opus-5-5"
        || model == "claude-opus-5"
        || model == "claude-sonnet-5-5"
        || model.starts_with("claude-fable-5")
}

/// The JSON body for a request.
pub fn body(request: &Request, stream: bool) -> Value {
    let messages: Vec<Value> = request
        .turns
        .iter()
        .map(|turn| json!({ "role": turn.role.as_str(), "content": turn.text }))
        .collect();
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "messages": messages,
    });
    if let Some(system) = &request.system {
        // The cache marker sits after the stable prefix (the system text),
        // so every call in a conversation reads it from the cache.
        body["system"] = json!([{
            "type": "text",
            "text": system,
            "cache_control": { "type": "ephemeral" },
        }]);
    }
    if let Some(effort) = request.effort {
        body["output_config"] = json!({ "effort": effort.as_str() });
    }
    if supports_fallbacks(&request.model) {
        body["fallbacks"] = json!("default");
    }
    if stream {
        body["stream"] = json!(true);
    }
    body
}

/// The provider's own message from an error body.
pub fn error_text(json: &Value) -> Option<String> {
    json.pointer("/error/message")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn read_usage(usage: &Value, into: &mut Usage) {
    let get = |name: &str| usage.get(name).and_then(Value::as_u64);
    if let Some(n) = get("input_tokens") {
        into.input = n;
    }
    if let Some(n) = get("cache_read_input_tokens") {
        into.cached_input = n;
    }
    if let Some(n) = get("cache_creation_input_tokens") {
        into.cache_write = n;
    }
    if let Some(n) = get("output_tokens") {
        into.output = n;
    }
}

fn stop_reason(value: Option<&str>) -> StopReason {
    match value {
        Some("end_turn" | "stop_sequence") | None => StopReason::EndTurn,
        Some("max_tokens") => StopReason::MaxTokens,
        Some("refusal") => StopReason::Refusal,
        Some(other) => StopReason::Other(other.to_owned()),
    }
}

/// Read a whole (non-streamed) reply. Thinking and fallback blocks are skipped;
/// only text reaches the person.
pub fn parse_reply(json: &Value) -> Result<Completion, LlmError> {
    let content = json
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| LlmError::Decode("reply has no content".into()))?;
    let text = content
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<String>();
    let mut usage = Usage::default();
    if let Some(u) = json.get("usage") {
        read_usage(u, &mut usage);
    }
    Ok(Completion {
        model: json
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        text,
        usage,
        stop: stop_reason(json.get("stop_reason").and_then(Value::as_str)),
    })
}

/// Decodes the Messages streaming events.
#[derive(Debug, Default)]
pub struct Decoder {
    usage: Usage,
    stop: Option<StopReason>,
}

impl EventDecoder for Decoder {
    fn decode(&mut self, event: SseEvent) -> Result<Vec<Delta>, LlmError> {
        let json: Value =
            serde_json::from_str(&event.data).map_err(|e| LlmError::Decode(e.to_string()))?;
        let kind = json.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "message_start" => {
                if let Some(u) = json.pointer("/message/usage") {
                    read_usage(u, &mut self.usage);
                }
                Ok(vec![])
            }
            "content_block_delta" => {
                let delta = json.get("delta");
                let is_text =
                    delta.and_then(|d| d.get("type")).and_then(Value::as_str) == Some("text_delta");
                match delta.and_then(|d| d.get("text")).and_then(Value::as_str) {
                    Some(text) if is_text && !text.is_empty() => {
                        Ok(vec![Delta::Text(text.to_owned())])
                    }
                    _ => Ok(vec![]),
                }
            }
            "message_delta" => {
                if let Some(reason) = json.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop = Some(stop_reason(Some(reason)));
                }
                if let Some(u) = json.get("usage") {
                    read_usage(u, &mut self.usage);
                }
                Ok(vec![])
            }
            "message_stop" => Ok(vec![Delta::Finished {
                usage: self.usage,
                stop: self.stop.take().unwrap_or(StopReason::EndTurn),
            }]),
            "error" => {
                let message = error_text(&json).unwrap_or_else(|| "unknown error".into());
                let overloaded =
                    json.pointer("/error/type").and_then(Value::as_str) == Some("overloaded_error");
                Err(if overloaded {
                    LlmError::Server {
                        status: 529,
                        message,
                    }
                } else {
                    LlmError::Server {
                        status: 500,
                        message,
                    }
                })
            }
            // ping, content_block_start/stop and anything new.
            _ => Ok(vec![]),
        }
    }
}

#[cfg(feature = "client")]
impl Provider for Anthropic {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn complete<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, Result<Completion, LlmError>> {
        Box::pin(async move {
            let response = provider::send(self.request(request, false), error_text).await?;
            parse_reply(&provider::read_json(response).await?)
        })
    }

    fn stream(&self, request: &Request) -> DeltaStream {
        provider::sse_stream(self.request(request, true), error_text, Decoder::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Effort, Turn};

    #[test]
    fn the_body_caches_the_system_prompt_and_asks_for_fallbacks() {
        let mut request = Request::new(vec![Turn::user("hi")]).with_system("Be brief.");
        request.model = "claude-opus-5-5".into();
        request.effort = Some(Effort::Low);
        let body = body(&request, true);
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(
            body["messages"][0],
            json!({"role": "user", "content": "hi"})
        );
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["stream"], true);
        assert!(body.get("temperature").is_none());
    }

    #[test]
    fn haiku_gets_no_fallbacks() {
        let mut request = Request::new(vec![Turn::user("hi")]);
        request.model = "claude-haiku-5-5".into();
        let body = body(&request, false);
        assert!(body.get("fallbacks").is_none());
        assert!(body.get("system").is_none());
        assert!(body.get("stream").is_none());
    }
}
