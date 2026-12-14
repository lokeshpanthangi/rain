//! OpenAI-compatible chat completions (`POST {base}/chat/completions`).
//!
//! One client covers OpenAI, Gemini's compatible endpoint, DeepSeek,
//! OpenRouter, Groq, Ollama and llama.cpp. They cache long prompts on their
//! own, so there is no cache marker to place.

#[cfg(feature = "client")]
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::error::LlmError;
#[cfg(feature = "client")]
use crate::provider::{self, ApiKey, DeltaStream, Provider};
use crate::sse::{EventDecoder, SseEvent};
use crate::types::{Completion, Delta, Request, StopReason, Usage};

pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

/// Calls any OpenAI-compatible server.
#[cfg(feature = "client")]
#[derive(Debug, Clone)]
pub struct OpenAiCompatible {
    name: String,
    base_url: String,
    key: Option<ApiKey>,
    http: reqwest::Client,
    /// OpenAI's own API wants `max_completion_tokens`; most others still
    /// read `max_tokens`.
    max_tokens_field: &'static str,
}

/// Which field carries the token limit for a server at `base_url`: OpenAI's
/// own API wants `max_completion_tokens`, most others still read `max_tokens`.
pub fn max_tokens_field(base_url: &str) -> &'static str {
    if base_url.contains("api.openai.com") {
        "max_completion_tokens"
    } else {
        "max_tokens"
    }
}

#[cfg(feature = "client")]
impl OpenAiCompatible {
    /// `name` is how model references and the usage table refer to it.
    /// A local server may need no key.
    pub fn new(name: impl Into<String>, base_url: impl Into<String>, key: Option<ApiKey>) -> Self {
        let base_url = base_url.into();
        let max_tokens_field = max_tokens_field(&base_url);
        Self {
            name: name.into(),
            base_url,
            key,
            http: provider::http_client(),
            max_tokens_field,
        }
    }

    fn request(&self, request: &Request, stream: bool) -> reqwest::RequestBuilder {
        let mut builder = self
            .http
            .post(provider::join_url(&self.base_url, "chat/completions"));
        if let Some(key) = &self.key {
            builder = builder.bearer_auth(key.expose());
        }
        builder.json(&body(request, stream, self.max_tokens_field))
    }
}

/// The JSON body for a request.
pub fn body(request: &Request, stream: bool, max_tokens_field: &str) -> Value {
    let mut messages = Vec::with_capacity(request.turns.len() + 1);
    if let Some(system) = &request.system {
        messages.push(json!({ "role": "system", "content": system }));
    }
    messages.extend(
        request
            .turns
            .iter()
            .map(|turn| json!({ "role": turn.role.as_str(), "content": turn.text })),
    );
    let mut body = json!({ "model": request.model, "messages": messages });
    body[max_tokens_field] = json!(request.max_tokens);
    if stream {
        body["stream"] = json!(true);
        body["stream_options"] = json!({ "include_usage": true });
    }
    body
}

/// The provider's own message from an error body.
pub fn error_text(json: &Value) -> Option<String> {
    json.pointer("/error/message")
        .or_else(|| json.get("error"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// OpenAI counts cached tokens inside `prompt_tokens`; split them out.
fn read_usage(usage: &Value) -> Usage {
    let prompt = usage
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(prompt);
    Usage {
        input: prompt - cached,
        cached_input: cached,
        cache_write: 0,
        output: usage
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    }
}

fn stop_reason(value: Option<&str>) -> StopReason {
    match value {
        Some("stop") | None => StopReason::EndTurn,
        Some("length") => StopReason::MaxTokens,
        Some("content_filter") => StopReason::Refusal,
        Some(other) => StopReason::Other(other.to_owned()),
    }
}

/// Read a whole (non-streamed) reply.
pub fn parse_reply(json: &Value) -> Result<Completion, LlmError> {
    let choice = json
        .pointer("/choices/0")
        .ok_or_else(|| LlmError::Decode("reply has no choices".into()))?;
    Ok(Completion {
        model: json
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        text: choice
            .pointer("/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        usage: json.get("usage").map(read_usage).unwrap_or_default(),
        stop: stop_reason(choice.get("finish_reason").and_then(Value::as_str)),
    })
}

/// Decodes `chat.completion.chunk` events up to `[DONE]`.
#[derive(Debug, Default)]
pub struct Decoder {
    usage: Usage,
    stop: Option<StopReason>,
}

impl EventDecoder for Decoder {
    fn decode(&mut self, event: SseEvent) -> Result<Vec<Delta>, LlmError> {
        if event.data.trim() == "[DONE]" {
            return Ok(vec![Delta::Finished {
                usage: self.usage,
                stop: self.stop.take().unwrap_or(StopReason::EndTurn),
            }]);
        }
        let json: Value =
            serde_json::from_str(&event.data).map_err(|e| LlmError::Decode(e.to_string()))?;
        if let Some(message) = error_text(&json) {
            return Err(LlmError::Server {
                status: 500,
                message,
            });
        }
        if let Some(usage) = json.get("usage").filter(|u| !u.is_null()) {
            self.usage = read_usage(usage);
        }
        let mut out = Vec::new();
        if let Some(choice) = json.pointer("/choices/0") {
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                self.stop = Some(stop_reason(Some(reason)));
            }
            if let Some(text) = choice.pointer("/delta/content").and_then(Value::as_str)
                && !text.is_empty()
            {
                out.push(Delta::Text(text.to_owned()));
            }
        }
        Ok(out)
    }
}

#[cfg(feature = "client")]
impl Provider for OpenAiCompatible {
    fn name(&self) -> &str {
        &self.name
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
    use crate::types::Turn;

    #[test]
    fn the_body_puts_the_system_prompt_first() {
        let mut request = Request::new(vec![Turn::user("hi")]).with_system("Be brief.");
        request.model = "gpt-x".into();
        let body = body(&request, true, "max_completion_tokens");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "hi");
        assert_eq!(body["max_completion_tokens"], 16_000);
        assert_eq!(body["stream_options"]["include_usage"], true);
    }

    #[test]
    fn cached_tokens_are_split_out_of_the_prompt() {
        let usage = read_usage(&json!({
            "prompt_tokens": 1000,
            "completion_tokens": 20,
            "prompt_tokens_details": { "cached_tokens": 800 }
        }));
        assert_eq!(usage.input, 200);
        assert_eq!(usage.cached_input, 800);
        assert_eq!(usage.output, 20);
    }

    #[test]
    fn openai_itself_gets_the_newer_token_field() {
        assert_eq!(max_tokens_field(OPENAI_BASE_URL), "max_completion_tokens");
        assert_eq!(max_tokens_field("http://localhost:11434/v1"), "max_tokens");
    }
}
