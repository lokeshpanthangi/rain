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
use crate::types::{Completion, Delta, Request, StopReason, ToolCall, Turn, Usage};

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
    for turn in &request.turns {
        push_messages(&mut messages, turn);
    }
    let mut body = json!({ "model": request.model, "messages": messages });
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.input_schema,
                    },
                })
            })
            .collect();
    }
    body[max_tokens_field] = json!(request.max_tokens);
    if stream {
        body["stream"] = json!(true);
        body["stream_options"] = json!({ "include_usage": true });
    }
    body
}

/// One turn as chat messages: tool results become `tool` messages, and an
/// assistant turn carries its tool calls.
fn push_messages(messages: &mut Vec<Value>, turn: &Turn) {
    for result in &turn.tool_results {
        let content = if result.is_error {
            format!("Error: {}", result.content)
        } else {
            result.content.clone()
        };
        messages.push(json!({
            "role": "tool",
            "tool_call_id": result.call_id,
            "content": content,
        }));
    }
    if turn.tool_calls.is_empty() {
        if !turn.images.is_empty() {
            let mut parts: Vec<Value> = turn
                .images
                .iter()
                .map(|image| {
                    json!({
                        "type": "image_url",
                        "image_url": { "url": format!("data:{};base64,{}", image.media_type, image.data) },
                    })
                })
                .collect();
            parts.push(json!({ "type": "text", "text": turn.text }));
            messages.push(json!({ "role": turn.role.as_str(), "content": parts }));
        } else if !turn.text.is_empty() || turn.tool_results.is_empty() {
            messages.push(json!({ "role": turn.role.as_str(), "content": turn.text }));
        }
        return;
    }
    let calls: Vec<Value> = turn
        .tool_calls
        .iter()
        .map(|call| {
            json!({
                "id": call.id,
                "type": "function",
                "function": { "name": call.name, "arguments": call.input.to_string() },
            })
        })
        .collect();
    let content = if turn.text.is_empty() {
        Value::Null
    } else {
        json!(turn.text)
    };
    messages.push(json!({ "role": "assistant", "content": content, "tool_calls": calls }));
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
        Some("tool_calls" | "function_call") => StopReason::ToolUse,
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
    /// Tool calls arriving in pieces: id, name and argument text, by index.
    calls: Vec<(String, String, String)>,
}

impl EventDecoder for Decoder {
    fn decode(&mut self, event: SseEvent) -> Result<Vec<Delta>, LlmError> {
        if event.data.trim() == "[DONE]" {
            let mut out: Vec<Delta> = std::mem::take(&mut self.calls)
                .into_iter()
                .filter(|(_, name, _)| !name.is_empty())
                .enumerate()
                .map(|(i, (id, name, args))| {
                    Delta::ToolCall(ToolCall {
                        id: if id.is_empty() {
                            format!("call_{i}")
                        } else {
                            id
                        },
                        name,
                        input: serde_json::from_str(&args).unwrap_or_else(|_| json!({})),
                    })
                })
                .collect();
            let mut stop = self.stop.take().unwrap_or(StopReason::EndTurn);
            // Some servers say "stop" even when they called a tool.
            if !out.is_empty() {
                stop = StopReason::ToolUse;
            }
            out.push(Delta::Finished {
                usage: self.usage,
                stop,
            });
            return Ok(out);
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
            if let Some(calls) = choice
                .pointer("/delta/tool_calls")
                .and_then(Value::as_array)
            {
                for (n, call) in calls.iter().enumerate() {
                    let index = call
                        .get("index")
                        .and_then(Value::as_u64)
                        .map_or(n, |i| i as usize)
                        .min(63);
                    if self.calls.len() <= index {
                        self.calls.resize(index + 1, Default::default());
                    }
                    let slot = &mut self.calls[index];
                    if let Some(id) = call.get("id").and_then(Value::as_str) {
                        slot.0 = id.to_owned();
                    }
                    if let Some(name) = call.pointer("/function/name").and_then(Value::as_str) {
                        slot.1.push_str(name);
                    }
                    if let Some(args) = call.pointer("/function/arguments").and_then(Value::as_str)
                    {
                        slot.2.push_str(args);
                    }
                }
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
    fn tool_rounds_become_tool_messages() {
        use crate::types::{Tool, ToolResult};
        let mut assistant = Turn::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "web_fetch".into(),
            input: json!({"url": "https://example.com"}),
        });
        let mut request = Request::new(vec![
            Turn::user("hi"),
            assistant,
            Turn::tool_results(vec![ToolResult {
                call_id: "c1".into(),
                content: "nope".into(),
                is_error: true,
            }]),
        ]);
        request.tools.push(Tool {
            name: "web_fetch".into(),
            description: "Read a page".into(),
            input_schema: json!({"type": "object"}),
        });
        let body = body(&request, false, "max_tokens");
        let messages = body["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1]["content"], Value::Null);
        assert_eq!(
            messages[1]["tool_calls"][0]["function"]["arguments"],
            r#"{"url":"https://example.com"}"#
        );
        assert_eq!(messages[2]["role"], "tool");
        assert_eq!(messages[2]["content"], "Error: nope");
        assert_eq!(body["tools"][0]["function"]["name"], "web_fetch");
    }

    #[test]
    fn streamed_tool_calls_are_joined_up() {
        let mut decoder = Decoder::default();
        let events = [
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"look","arguments":"{\"q\":"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"tea\"}"}}]},"finish_reason":"stop"}]}"#,
            "[DONE]",
        ];
        let mut out = Vec::new();
        for data in events {
            out.extend(
                decoder
                    .decode(SseEvent {
                        event: None,
                        data: data.into(),
                    })
                    .expect("decodes"),
            );
        }
        assert_eq!(
            out[0],
            Delta::ToolCall(ToolCall {
                id: "c1".into(),
                name: "look".into(),
                input: json!({"q": "tea"}),
            })
        );
        assert!(matches!(
            out[1],
            Delta::Finished {
                stop: StopReason::ToolUse,
                ..
            }
        ));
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
