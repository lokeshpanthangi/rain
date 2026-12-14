#![cfg(feature = "client")]

//! Both wire formats against recorded replies, served by wiremock.

use futures_util::StreamExt;
use rain_llm::anthropic::{self, Anthropic};
use rain_llm::openai::OpenAiCompatible;
use rain_llm::{ApiKey, Delta, LlmError, Provider, Request, StopReason, Turn, Usage};
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(model: &str) -> Request {
    let mut request = Request::new(vec![Turn::user("Hi")]).with_system("Be brief.");
    request.model = model.to_owned();
    request.max_tokens = 1024;
    request
}

fn key() -> ApiKey {
    ApiKey::new("sk-test").expect("key")
}

fn sse(events: &[(&str, serde_json::Value)]) -> String {
    events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect()
}

async fn collect(provider: &dyn Provider, request: &Request) -> Vec<Result<Delta, LlmError>> {
    provider.stream(request).collect().await
}

// ---- Anthropic ----------------------------------------------------------

#[tokio::test]
async fn anthropic_complete_reads_text_and_cache_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "sk-test"))
        .and(header("anthropic-version", anthropic::API_VERSION))
        .and(body_partial_json(json!({
            "model": "claude-haiku-5-5",
            "max_tokens": 1024,
            "system": [{"type": "text", "text": "Be brief.", "cache_control": {"type": "ephemeral"}}],
            "messages": [{"role": "user", "content": "Hi"}],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "model": "claude-haiku-5-5",
            "content": [
                {"type": "thinking", "thinking": "", "signature": "x"},
                {"type": "text", "text": "Hello"},
                {"type": "text", "text": " there."}
            ],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 12,
                "cache_read_input_tokens": 900,
                "cache_creation_input_tokens": 0,
                "output_tokens": 5
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = Anthropic::new(server.uri(), key());
    let reply = client
        .complete(&request("claude-haiku-5-5"))
        .await
        .expect("reply");
    assert_eq!(reply.text, "Hello there.");
    assert_eq!(reply.stop, StopReason::EndTurn);
    assert_eq!(
        reply.usage,
        Usage {
            input: 12,
            cached_input: 900,
            cache_write: 0,
            output: 5
        }
    );
}

#[tokio::test]
async fn anthropic_opus_asks_for_fallbacks_and_reports_refusals() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("anthropic-beta", anthropic::FALLBACK_BETA))
        .and(body_partial_json(json!({ "fallbacks": "default" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "model": "claude-opus-5-5",
            "content": [],
            "stop_reason": "refusal",
            "usage": {"input_tokens": 3, "output_tokens": 0}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let reply = Anthropic::new(server.uri(), key())
        .complete(&request("claude-opus-5-5"))
        .await
        .expect("reply");
    assert_eq!(reply.stop, StopReason::Refusal);
    assert_eq!(reply.text, "");
}

#[tokio::test]
async fn anthropic_stream_yields_text_then_finished() {
    let server = MockServer::start().await;
    let body = sse(&[
        (
            "message_start",
            json!({"type": "message_start", "message": {"model": "claude-haiku-5-5", "usage": {"input_tokens": 10, "cache_read_input_tokens": 50, "output_tokens": 1}}}),
        ),
        (
            "content_block_start",
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
        ),
        (
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "x"}}),
        ),
        ("ping", json!({"type": "ping"})),
        (
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "Hel"}}),
        ),
        (
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "lo"}}),
        ),
        (
            "message_delta",
            json!({"type": "message_delta", "delta": {"stop_reason": "max_tokens"}, "usage": {"output_tokens": 7}}),
        ),
        ("message_stop", json!({"type": "message_stop"})),
    ]);
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_partial_json(json!({ "stream": true })))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    let client = Anthropic::new(server.uri(), key());
    let items = collect(&client, &request("claude-haiku-5-5")).await;
    let mut items: Vec<Delta> = items.into_iter().map(|i| i.expect("ok")).collect();
    // The whole reply comes back too, for tool loops: the thinking block
    // with its signature, then the text.
    let raw = items.remove(2);
    let Delta::Raw(raw) = raw else {
        panic!("expected the raw reply, got {raw:?}");
    };
    assert_eq!(raw[0]["signature"], "x");
    assert_eq!(raw[1]["text"], "Hello");
    assert_eq!(
        items,
        vec![
            Delta::Text("Hel".into()),
            Delta::Text("lo".into()),
            Delta::Finished {
                usage: Usage {
                    input: 10,
                    cached_input: 50,
                    cache_write: 0,
                    output: 7
                },
                stop: StopReason::MaxTokens
            },
        ]
    );
}

#[tokio::test]
async fn anthropic_stream_cut_short_is_an_error() {
    let server = MockServer::start().await;
    let body = sse(&[
        (
            "message_start",
            json!({"type": "message_start", "message": {"usage": {"input_tokens": 1}}}),
        ),
        (
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Part"}}),
        ),
    ]) + "event: content_block_delta\ndata: {\"type\":";
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    let items = collect(
        &Anthropic::new(server.uri(), key()),
        &request("claude-haiku-5-5"),
    )
    .await;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0], Ok(Delta::Text("Part".into())));
    assert_eq!(items[1], Err(LlmError::StreamCut));
}

#[tokio::test]
async fn anthropic_error_event_mid_stream_is_an_error() {
    let server = MockServer::start().await;
    let body = sse(&[(
        "error",
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
    )]);
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    let items = collect(
        &Anthropic::new(server.uri(), key()),
        &request("claude-haiku-5-5"),
    )
    .await;
    assert_eq!(
        items,
        vec![Err(LlmError::Server {
            status: 529,
            message: "Overloaded".into()
        })]
    );
}

#[tokio::test]
async fn anthropic_rate_limit_carries_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "7")
                .set_body_json(json!({"type": "error", "error": {"type": "rate_limit_error", "message": "Too many requests"}})),
        )
        .mount(&server)
        .await;

    let client = Anthropic::new(server.uri(), key());
    let err = client
        .complete(&request("claude-haiku-5-5"))
        .await
        .expect_err("limited");
    assert_eq!(
        err,
        LlmError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(7)),
            message: "Too many requests".into()
        }
    );
    // The stream reports the same error as its only item.
    let items = collect(&client, &request("claude-haiku-5-5")).await;
    assert!(matches!(
        items.as_slice(),
        [Err(LlmError::RateLimited { .. })]
    ));
}

#[tokio::test]
async fn anthropic_server_and_client_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(json!({"model": "broken"})))
        .respond_with(ResponseTemplate::new(503).set_body_string("<html>bad gateway</html>"))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_partial_json(json!({"model": "unknown"})))
        .respond_with(ResponseTemplate::new(404).set_body_json(
            json!({"type": "error", "error": {"type": "not_found_error", "message": "model: unknown"}}),
        ))
        .mount(&server)
        .await;

    let client = Anthropic::new(server.uri(), key());
    let err = client.complete(&request("broken")).await.expect_err("5xx");
    assert_eq!(
        err,
        LlmError::Server {
            status: 503,
            message: "<html>bad gateway</html>".into()
        }
    );
    assert!(err.is_retryable());
    let err = client.complete(&request("unknown")).await.expect_err("4xx");
    assert_eq!(
        err,
        LlmError::Rejected {
            status: 404,
            message: "model: unknown".into()
        }
    );
}

// ---- OpenAI-compatible ---------------------------------------------------

#[tokio::test]
async fn openai_complete_reads_text_and_cached_tokens() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer sk-test"))
        .and(body_partial_json(json!({
            "model": "gpt-small",
            "max_tokens": 1024,
            "messages": [
                {"role": "system", "content": "Be brief."},
                {"role": "user", "content": "Hi"}
            ]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chatcmpl-1",
            "model": "gpt-small-2026",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hello."}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 100, "completion_tokens": 3, "prompt_tokens_details": {"cached_tokens": 64}}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = OpenAiCompatible::new("openai", format!("{}/v1", server.uri()), Some(key()));
    let reply = client.complete(&request("gpt-small")).await.expect("reply");
    assert_eq!(reply.text, "Hello.");
    assert_eq!(reply.model, "gpt-small-2026");
    assert_eq!(
        reply.usage,
        Usage {
            input: 36,
            cached_input: 64,
            cache_write: 0,
            output: 3
        }
    );
}

#[tokio::test]
async fn openai_stream_with_usage_chunk_and_done() {
    let server = MockServer::start().await;
    let chunk = |content: Option<&str>, finish: Option<&str>| json!({"choices": [{"index": 0, "delta": {"content": content}, "finish_reason": finish}]});
    let body = format!(
        "data: {}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        chunk(Some("Hel"), None),
        chunk(Some("lo"), None),
        chunk(None, Some("stop")),
        json!({"choices": [], "usage": {"prompt_tokens": 9, "completion_tokens": 2}}),
    );
    Mock::given(method("POST"))
        .and(body_partial_json(
            json!({"stream": true, "stream_options": {"include_usage": true}}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    // A local server with no key: no Authorization header is sent.
    let client = OpenAiCompatible::new("openai", server.uri(), None);
    let items: Vec<Delta> = collect(&client, &request("llama"))
        .await
        .into_iter()
        .map(|i| i.expect("ok"))
        .collect();
    assert_eq!(
        items,
        vec![
            Delta::Text("Hel".into()),
            Delta::Text("lo".into()),
            Delta::Finished {
                usage: Usage {
                    input: 9,
                    cached_input: 0,
                    cache_write: 0,
                    output: 2
                },
                stop: StopReason::EndTurn
            },
        ]
    );
    let received = server.received_requests().await.expect("recorded");
    assert!(received[0].headers.get("authorization").is_none());
}

#[tokio::test]
async fn openai_stream_without_done_is_cut() {
    let server = MockServer::start().await;
    let body = format!(
        "data: {}\n\n",
        json!({"choices": [{"delta": {"content": "Part"}, "finish_reason": null}]})
    );
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    let items = collect(
        &OpenAiCompatible::new("openai", server.uri(), None),
        &request("m"),
    )
    .await;
    assert_eq!(
        items,
        vec![Ok(Delta::Text("Part".into())), Err(LlmError::StreamCut)]
    );
}

#[tokio::test]
async fn openai_errors_map_like_anthropic() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429).set_body_json(
                json!({"error": {"message": "Rate limit reached", "type": "requests"}}),
            ),
        )
        .mount(&server)
        .await;

    let err = OpenAiCompatible::new("openai", server.uri(), Some(key()))
        .complete(&request("m"))
        .await
        .expect_err("limited");
    assert_eq!(
        err,
        LlmError::RateLimited {
            retry_after: None,
            message: "Rate limit reached".into()
        }
    );
}

#[tokio::test]
async fn nothing_listening_is_a_network_error() {
    // Bind and drop to get a port with nothing on it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("addr")
        .port();
    let err = OpenAiCompatible::new("openai", format!("http://127.0.0.1:{port}"), None)
        .complete(&request("m"))
        .await
        .expect_err("refused");
    assert!(matches!(err, LlmError::Network(_)), "{err:?}");
}
