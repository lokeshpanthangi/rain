//! The Anthropic Messages API (`POST /v1/messages`), over raw HTTP since
//! there is no official Rust SDK.

#[cfg(feature = "client")]
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::error::LlmError;
#[cfg(feature = "client")]
use crate::provider::{self, ApiKey, DeltaStream, Provider};
use crate::sse::{EventDecoder, SseEvent};
use crate::types::{Completion, Delta, Request, StopReason, ToolCall, Turn, Usage};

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
    let mut messages: Vec<Value> = request.turns.iter().map(message).collect();
    pair_server_results(&mut messages);
    // With history to reuse, a second marker sits on the newest message, so
    // the next call (the next tool round or the next message in the chat)
    // reads everything up to here from the cache.
    if messages.len() > 1
        && let Some(last) = messages.last_mut()
    {
        mark_for_cache(last);
    }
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
    if !request.tools.is_empty() || !request.server_tools.is_empty() {
        let mut tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.input_schema,
                })
            })
            .collect();
        tools.extend(request.server_tools.iter().cloned());
        body["tools"] = Value::Array(tools);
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

/// True for a server tool's result block (`web_search_tool_result` and the
/// like), as opposed to a result the app sends back (`tool_result`).
fn is_server_result(block: &Value) -> bool {
    block["type"]
        .as_str()
        .is_some_and(|t| t.ends_with("_tool_result") && t != "tool_result")
}

/// A server tool (web search, code run) used in the same reply as one of the
/// phone's tools can have its result arrive at the start of the next reply.
/// The API takes that once, but refuses it in every later call ("tool use ...
/// found without a corresponding result"), so the result goes back beside its
/// use. A use whose result never came is dropped, unless it is in the newest
/// reply, where its result may still be on its way.
fn pair_server_results(messages: &mut [Value]) {
    let last_assistant = messages.iter().rposition(|m| m["role"] == "assistant");
    for i in 0..messages.len() {
        if messages[i]["role"] != "assistant" {
            continue;
        }
        let Some(blocks) = messages[i]["content"].as_array() else {
            continue;
        };
        let unpaired: Vec<String> = blocks
            .iter()
            .filter(|b| b["type"] == "server_tool_use")
            .filter_map(|b| b["id"].as_str().map(str::to_owned))
            .filter(|id| {
                !blocks
                    .iter()
                    .any(|r| is_server_result(r) && r["tool_use_id"] == id.as_str())
            })
            .collect();
        for id in unpaired {
            // Look for the result in a later reply.
            let mut found = None;
            for later in messages.iter_mut().skip(i + 1) {
                if later["role"] != "assistant" {
                    continue;
                }
                if let Some(list) = later["content"].as_array_mut()
                    && let Some(at) = list
                        .iter()
                        .position(|r| is_server_result(r) && r["tool_use_id"] == id.as_str())
                {
                    found = Some(list.remove(at));
                    if list.is_empty() {
                        list.push(json!({ "type": "text", "text": "…" }));
                    }
                    break;
                }
            }
            let Some(list) = messages[i]["content"].as_array_mut() else {
                continue;
            };
            let Some(at) = list
                .iter()
                .position(|b| b["type"] == "server_tool_use" && b["id"] == id.as_str())
            else {
                continue;
            };
            match found {
                Some(result) => list.insert(at + 1, result),
                None if Some(i) != last_assistant => {
                    list.remove(at);
                    if list.is_empty() {
                        list.push(json!({ "type": "text", "text": "…" }));
                    }
                }
                None => {}
            }
        }
    }
}

/// Puts a cache marker on the last block of a message that can carry one.
fn mark_for_cache(message: &mut Value) {
    let marker = json!({ "type": "ephemeral" });
    match &mut message["content"] {
        Value::String(text) if !text.is_empty() => {
            message["content"] = json!([{ "type": "text", "text": text, "cache_control": marker }]);
        }
        Value::Array(blocks) => {
            if let Some(block) = blocks.iter_mut().rev().find(|b| {
                matches!(
                    b["type"].as_str(),
                    Some("text" | "image" | "tool_result" | "tool_use" | "document")
                ) && !(b["type"] == "text" && b["text"].as_str().is_some_and(str::is_empty))
            }) {
                block["cache_control"] = marker;
            }
        }
        _ => {}
    }
}

/// One message. Plain text stays a string; tool rounds become blocks.
fn message(turn: &Turn) -> Value {
    if let Some(raw) = &turn.raw {
        return json!({ "role": turn.role.as_str(), "content": raw });
    }
    if !turn.has_tools() && turn.images.is_empty() {
        return json!({ "role": turn.role.as_str(), "content": turn.text });
    }
    let mut blocks = Vec::new();
    for image in &turn.images {
        blocks.push(json!({
            "type": "image",
            "source": { "type": "base64", "media_type": image.media_type, "data": image.data },
        }));
    }
    for result in &turn.tool_results {
        blocks.push(json!({
            "type": "tool_result",
            "tool_use_id": result.call_id,
            "content": result.content,
            "is_error": result.is_error,
        }));
    }
    if !turn.text.is_empty() {
        blocks.push(json!({ "type": "text", "text": turn.text }));
    }
    for call in &turn.tool_calls {
        blocks.push(json!({
            "type": "tool_use",
            "id": call.id,
            "name": call.name,
            "input": call.input,
        }));
    }
    json!({ "role": turn.role.as_str(), "content": blocks })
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
        Some("tool_use") => StopReason::ToolUse,
        Some("pause_turn") => StopReason::Paused,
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

/// Decodes the Messages streaming events. Besides the text, it rebuilds
/// every content block (thinking, tool calls, server tool results), so a
/// tool loop can send the reply back exactly as it came.
#[derive(Debug, Default)]
pub struct Decoder {
    usage: Usage,
    stop: Option<StopReason>,
    blocks: Vec<Value>,
    /// Tool input arriving as pieces of JSON, by block index.
    partial: Vec<(usize, String)>,
}

impl Decoder {
    fn block(&mut self, index: usize) -> Option<&mut Value> {
        self.blocks.get_mut(index)
    }

    fn finish_block(&mut self, index: usize) -> Option<Delta> {
        let json = self
            .partial
            .iter()
            .position(|(i, _)| *i == index)
            .map(|at| self.partial.swap_remove(at).1);
        let block = self.blocks.get_mut(index)?;
        if let Some(json) = json {
            let input = if json.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(&json).unwrap_or_else(|_| json!({}))
            };
            block["input"] = input;
        }
        if block.get("type").and_then(Value::as_str) == Some("tool_use") {
            return Some(Delta::ToolCall(ToolCall {
                id: block["id"].as_str().unwrap_or_default().to_owned(),
                name: block["name"].as_str().unwrap_or_default().to_owned(),
                input: block.get("input").cloned().unwrap_or_else(|| json!({})),
            }));
        }
        None
    }
}

fn index_of(json: &Value) -> usize {
    json.get("index").and_then(Value::as_u64).unwrap_or(0) as usize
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
            "content_block_start" => {
                let index = index_of(&json);
                let block = json.get("content_block").cloned().unwrap_or(Value::Null);
                if self.blocks.len() <= index {
                    self.blocks.resize(index + 1, Value::Null);
                }
                self.blocks[index] = block;
                Ok(vec![])
            }
            "content_block_delta" => {
                let index = index_of(&json);
                let Some(delta) = json.get("delta") else {
                    return Ok(vec![]);
                };
                let text = |name: &str| delta.get(name).and_then(Value::as_str).unwrap_or("");
                match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                    "text_delta" => {
                        let piece = text("text");
                        // A text block whose start never arrived still counts.
                        if self.blocks.get(index).is_none_or(Value::is_null) {
                            if self.blocks.len() <= index {
                                self.blocks.resize(index + 1, Value::Null);
                            }
                            self.blocks[index] = json!({ "type": "text", "text": "" });
                        }
                        if let Some(Value::String(so_far)) =
                            self.block(index).and_then(|b| b.get_mut("text"))
                        {
                            so_far.push_str(piece);
                        }
                        if piece.is_empty() {
                            Ok(vec![])
                        } else {
                            Ok(vec![Delta::Text(piece.to_owned())])
                        }
                    }
                    "input_json_delta" => {
                        let piece = text("partial_json");
                        match self.partial.iter_mut().find(|(i, _)| *i == index) {
                            Some((_, json)) => json.push_str(piece),
                            None => self.partial.push((index, piece.to_owned())),
                        }
                        Ok(vec![])
                    }
                    "thinking_delta" => {
                        let piece = text("thinking").to_owned();
                        if let Some(Value::String(so_far)) =
                            self.block(index).and_then(|b| b.get_mut("thinking"))
                        {
                            so_far.push_str(&piece);
                        }
                        Ok(vec![])
                    }
                    "signature_delta" => {
                        let signature = text("signature").to_owned();
                        if let Some(block) = self.block(index) {
                            block["signature"] = json!(signature);
                        }
                        Ok(vec![])
                    }
                    "citations_delta" => {
                        let citation = delta.get("citation").cloned().unwrap_or(Value::Null);
                        if let Some(block) = self.block(index) {
                            match block.get_mut("citations").and_then(Value::as_array_mut) {
                                Some(list) => list.push(citation),
                                None => block["citations"] = json!([citation]),
                            }
                        }
                        Ok(vec![])
                    }
                    _ => Ok(vec![]),
                }
            }
            "content_block_stop" => Ok(self.finish_block(index_of(&json)).into_iter().collect()),
            "message_delta" => {
                if let Some(reason) = json.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop = Some(stop_reason(Some(reason)));
                }
                if let Some(u) = json.get("usage") {
                    read_usage(u, &mut self.usage);
                }
                Ok(vec![])
            }
            "message_stop" => {
                let blocks: Vec<Value> = std::mem::take(&mut self.blocks)
                    .into_iter()
                    .filter(|b| !b.is_null())
                    .collect();
                Ok(vec![
                    Delta::Raw(Value::Array(blocks)),
                    Delta::Finished {
                        usage: self.usage,
                        stop: self.stop.take().unwrap_or(StopReason::EndTurn),
                    },
                ])
            }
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
            // ping and anything new.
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
    fn the_newest_message_of_a_longer_chat_is_marked_for_the_cache() {
        let request = Request::new(vec![
            Turn::user("first"),
            Turn::assistant("ok"),
            Turn::user("second"),
        ])
        .with_system("Be brief.");
        let body = body(&request, false);
        assert_eq!(body["messages"][0]["content"], "first");
        assert_eq!(
            body["messages"][2]["content"][0],
            json!({"type": "text", "text": "second", "cache_control": {"type": "ephemeral"}})
        );
        // Two markers in all: the system text and the newest message.
        assert_eq!(body.to_string().matches("cache_control").count(), 2);
    }

    #[test]
    fn a_server_result_that_came_a_reply_late_goes_back_beside_its_use() {
        // Seen live (Dec 16): web search and a phone tool in one reply; the
        // search result came at the start of the next reply, and the call
        // after that was refused with a 400.
        let mut first = Turn::assistant("");
        first.raw = Some(json!([
            {"type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search", "input": {"query": "flights"}},
            {"type": "tool_use", "id": "toolu_1", "name": "upcoming_trips", "input": {}},
        ]));
        let mut results = Turn::user("");
        results.tool_results = vec![crate::types::ToolResult {
            call_id: "toolu_1".to_owned(),
            content: "none".to_owned(),
            is_error: false,
        }];
        let mut second = Turn::assistant("");
        second.raw = Some(json!([
            {"type": "web_search_tool_result", "tool_use_id": "srvtoolu_1", "content": []},
            {"type": "text", "text": "Cheapest is ₹3,460."},
        ]));
        let mut stray = Turn::assistant("");
        stray.raw = Some(json!([
            {"type": "server_tool_use", "id": "srvtoolu_2", "name": "web_search", "input": {}},
            {"type": "text", "text": "Done."},
        ]));
        let request = Request::new(vec![
            Turn::user("find me cheapest flight"),
            first,
            results,
            second,
            Turn::user("Check more sites."),
            stray,
            Turn::user("thanks"),
            Turn::assistant("Anytime."),
            Turn::user("bye"),
        ]);
        let body = body(&request, false);
        let m = &body["messages"];
        assert_eq!(m[1]["content"][1]["type"], "web_search_tool_result");
        assert_eq!(m[1]["content"][2]["type"], "tool_use");
        assert_eq!(m[3]["content"][0]["text"], "Cheapest is ₹3,460.");
        // A use whose result never came is left out of an older reply.
        assert_eq!(m[5]["content"].as_array().expect("blocks").len(), 1);
        assert_eq!(m[5]["content"][0]["text"], "Done.");
    }

    #[test]
    fn tool_rounds_become_blocks_and_raw_content_goes_back_as_it_came() {
        use crate::types::{Tool, ToolResult};
        let mut assistant = Turn::assistant("Let me look.");
        assistant.tool_calls.push(ToolCall {
            id: "t1".into(),
            name: "web_fetch".into(),
            input: json!({"url": "https://example.com"}),
        });
        let mut replayed = Turn::assistant("ignored");
        replayed.raw = Some(json!([{"type": "thinking", "thinking": "", "signature": "s"}]));
        let mut request = Request::new(vec![
            Turn::user("hi"),
            assistant,
            Turn::tool_results(vec![ToolResult {
                call_id: "t1".into(),
                content: "page".into(),
                is_error: false,
            }]),
            replayed,
        ]);
        request.model = "claude-haiku-5-5".into();
        request.tools.push(Tool {
            name: "web_fetch".into(),
            description: "Read a page".into(),
            input_schema: json!({"type": "object"}),
        });
        request
            .server_tools
            .push(json!({"type": "web_search_20260318", "name": "web_search"}));
        let body = body(&request, false);
        assert_eq!(body["messages"][1]["content"][0]["type"], "text");
        assert_eq!(body["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "t1");
        assert_eq!(body["messages"][3]["content"][0]["signature"], "s");
        assert_eq!(body["tools"][0]["name"], "web_fetch");
        assert_eq!(body["tools"][1]["type"], "web_search_20260318");
    }

    #[test]
    fn the_stream_rebuilds_tool_calls_and_every_block() {
        let mut decoder = Decoder::default();
        let events = [
            r#"{"type":"message_start","message":{"usage":{"input_tokens":5}}}"#,
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}"#,
            r#"{"type":"content_block_stop","index":0}"#,
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hi"}}"#,
            r#"{"type":"content_block_stop","index":1}"#,
            r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t1","name":"lookup","input":{}}}"#,
            r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"q\":"}}"#,
            r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"\"tea\"}"}}"#,
            r#"{"type":"content_block_stop","index":2}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}"#,
            r#"{"type":"message_stop"}"#,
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
        assert_eq!(out[0], Delta::Text("Hi".into()));
        assert_eq!(
            out[1],
            Delta::ToolCall(ToolCall {
                id: "t1".into(),
                name: "lookup".into(),
                input: json!({"q": "tea"}),
            })
        );
        let Delta::Raw(raw) = &out[2] else {
            panic!("expected raw content, got {:?}", out[2]);
        };
        assert_eq!(raw[0]["signature"], "sig");
        assert_eq!(raw[1]["text"], "Hi");
        assert_eq!(raw[2]["input"]["q"], "tea");
        assert!(matches!(
            out[3],
            Delta::Finished {
                stop: StopReason::ToolUse,
                ..
            }
        ));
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
