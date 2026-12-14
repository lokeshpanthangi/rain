//! The provider trait and the HTTP plumbing both wire formats share.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use futures_util::future::BoxFuture;
use futures_util::stream::{self, BoxStream, StreamExt};

use crate::error::LlmError;
use crate::sse::{SseEvent, SseParser};
use crate::types::{Completion, Delta, Request};

/// A stream of reply pieces. It ends after [`Delta::Finished`] or an error.
pub type DeltaStream = BoxStream<'static, Result<Delta, LlmError>>;

/// One model service.
pub trait Provider: Send + Sync + fmt::Debug {
    /// Short name used in `provider/model` references and the usage table.
    fn name(&self) -> &str;

    /// Ask for a whole reply at once.
    fn complete<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, Result<Completion, LlmError>>;

    /// Ask for a reply piece by piece.
    fn stream(&self, request: &Request) -> DeltaStream;
}

/// An API key. Its `Debug` output never shows the key.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// `None` for an empty or blank value, so an unset `.env` line counts as unset.
    pub fn new(key: impl Into<String>) -> Option<Self> {
        let key = key.into().trim().to_owned();
        (!key.is_empty()).then_some(Self(key))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

/// The reqwest client every provider uses.
pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        // A gap this long between bytes means the connection is dead. Whole
        // replies can take minutes, so there is no overall limit.
        .read_timeout(Duration::from_secs(120))
        .user_agent(concat!("rain/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Join a base URL and a path without doubling or dropping the slash.
pub(crate) fn join_url(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

/// Send a request and turn transport failures and non-2xx answers into
/// [`LlmError`]s. `error_text` pulls the provider's message out of an error body.
pub(crate) async fn send(
    request: reqwest::RequestBuilder,
    error_text: fn(&serde_json::Value) -> Option<String>,
) -> Result<reqwest::Response, LlmError> {
    let response = request.send().await.map_err(LlmError::from_reqwest)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|json| error_text(&json))
        .unwrap_or_else(|| shorten(&body));
    Err(LlmError::from_status(status, retry_after, message))
}

/// Read a JSON body, mapping failures to [`LlmError`].
pub(crate) async fn read_json(response: reqwest::Response) -> Result<serde_json::Value, LlmError> {
    let bytes = response.bytes().await.map_err(LlmError::from_reqwest)?;
    serde_json::from_slice(&bytes).map_err(|e| LlmError::Decode(e.to_string()))
}

fn shorten(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(300) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_owned(),
    }
}

/// Turns each SSE event into deltas. Returning [`Delta::Finished`] ends the stream.
pub(crate) trait EventDecoder: Send + 'static {
    fn decode(&mut self, event: SseEvent) -> Result<Vec<Delta>, LlmError>;
}

struct SseState<D> {
    body: Option<BoxStream<'static, reqwest::Result<Vec<u8>>>>,
    parser: SseParser,
    decoder: D,
    ready: VecDeque<Result<Delta, LlmError>>,
    done: bool,
}

/// Start a request whose answer is an SSE stream, and decode it lazily.
pub(crate) fn sse_stream<D: EventDecoder>(
    request: reqwest::RequestBuilder,
    error_text: fn(&serde_json::Value) -> Option<String>,
    decoder: D,
) -> DeltaStream {
    let start = async move {
        match send(request, error_text).await {
            Ok(response) => {
                let body = response
                    .bytes_stream()
                    .map(|chunk| chunk.map(|b| b.to_vec()))
                    .boxed();
                SseState {
                    body: Some(body),
                    parser: SseParser::new(),
                    decoder,
                    ready: VecDeque::new(),
                    done: false,
                }
            }
            Err(err) => SseState {
                body: None,
                parser: SseParser::new(),
                decoder,
                ready: VecDeque::from([Err(err)]),
                done: true,
            },
        }
    };
    stream::once(start)
        .flat_map(|state| stream::unfold(state, next_delta))
        .boxed()
}

async fn next_delta<D: EventDecoder>(
    mut state: SseState<D>,
) -> Option<(Result<Delta, LlmError>, SseState<D>)> {
    loop {
        if let Some(item) = state.ready.pop_front() {
            return Some((item, state));
        }
        if state.done {
            return None;
        }
        let body = state.body.as_mut()?;
        match body.next().await {
            Some(Ok(chunk)) => {
                for event in state.parser.push(&chunk) {
                    match state.decoder.decode(event) {
                        Ok(deltas) => {
                            for delta in deltas {
                                let finished = matches!(delta, Delta::Finished { .. });
                                state.ready.push_back(Ok(delta));
                                if finished {
                                    state.done = true;
                                    break;
                                }
                            }
                        }
                        Err(err) => {
                            state.ready.push_back(Err(err));
                            state.done = true;
                        }
                    }
                    if state.done {
                        break;
                    }
                }
            }
            Some(Err(err)) => {
                state
                    .ready
                    .push_back(Err(match LlmError::from_reqwest(err) {
                        LlmError::Network(_) => LlmError::StreamCut,
                        other => other,
                    }));
                state.done = true;
            }
            None => {
                // The body ended before the provider said it was finished.
                state.ready.push_back(Err(LlmError::StreamCut));
                state.done = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_never_show_in_debug_output() {
        let key = ApiKey::new("sk-secret").expect("key");
        assert_eq!(format!("{key:?}"), "ApiKey(..)");
        assert!(ApiKey::new("  ").is_none());
    }

    #[test]
    fn urls_join_with_one_slash() {
        assert_eq!(join_url("http://x/v1/", "/chat"), "http://x/v1/chat");
        assert_eq!(join_url("http://x", "v1/messages"), "http://x/v1/messages");
    }
}
