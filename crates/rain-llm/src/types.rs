//! Provider-neutral request and reply types.

use serde_json::Value;

/// Who said a turn. System text goes in [`Request::system`], not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnRole {
    User,
    Assistant,
}

impl TurnRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

/// One message in the conversation sent to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub role: TurnRole,
    pub text: String,
    /// Tools the model asked to run (assistant turns).
    pub tool_calls: Vec<ToolCall>,
    /// What those tools returned (user turns).
    pub tool_results: Vec<ToolResult>,
    /// The provider's own content for an assistant turn, sent back exactly
    /// as it came (Anthropic: thinking, server tools, citations). When set,
    /// it replaces `text` and `tool_calls` in the request.
    pub raw: Option<Value>,
    /// Pictures the person attached (user turns), for models that can see.
    pub images: Vec<Image>,
}

/// A picture sent with a turn, already encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// "image/jpeg", "image/png", "image/webp" or "image/gif".
    pub media_type: String,
    /// The bytes, base64 encoded.
    pub data: String,
}

impl Turn {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::User,
            text: text.into(),
            tool_calls: Vec::new(),
            tool_results: Vec::new(),
            raw: None,
            images: Vec::new(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::Assistant,
            ..Self::user(text)
        }
    }

    /// The person's side of a tool round: what each tool returned.
    pub fn tool_results(results: Vec<ToolResult>) -> Self {
        Self {
            tool_results: results,
            ..Self::user("")
        }
    }

    /// Whether this turn carries anything besides plain text.
    pub fn has_tools(&self) -> bool {
        !self.tool_calls.is_empty() || !self.tool_results.is_empty() || self.raw.is_some()
    }

    /// Whether this reply used a server tool (web search, code run) whose
    /// result hasn't come yet. Next to one of the phone's tools, the result
    /// can arrive at the start of the next reply. Until it does, the turn
    /// that answers this one may hold tool results only: the API refuses any
    /// other text there (checked live, Dec 16).
    pub fn waits_on_server_result(&self) -> bool {
        let Some(blocks) = self.raw.as_ref().and_then(Value::as_array) else {
            return false;
        };
        blocks
            .iter()
            .filter(|b| b["type"] == "server_tool_use")
            .any(|use_| {
                !blocks.iter().any(|b| {
                    b["type"]
                        .as_str()
                        .is_some_and(|t| t.ends_with("_tool_result") && t != "tool_result")
                        && b["tool_use_id"] == use_["id"]
                })
            })
    }
}

/// A tool the model may call. `input_schema` is a JSON Schema object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// The model asking to run a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
}

/// What a tool returned, for the call with `call_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub call_id: String,
    pub content: String,
    pub is_error: bool,
}

/// How hard the model should think (Anthropic `output_config.effort`).
/// Ignored by OpenAI-compatible servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// One call to a model.
///
/// The system text is the stable prefix: it never changes between calls in a
/// conversation, so providers that support prompt caching cache it (the
/// cache marker goes right after it). Anything that changes per call belongs
/// in `turns`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The provider's model name. [`crate::Llm`] fills this in from the router.
    pub model: String,
    pub system: Option<String>,
    pub turns: Vec<Turn>,
    pub max_tokens: u32,
    pub effort: Option<Effort>,
    /// Tools the app runs itself.
    pub tools: Vec<Tool>,
    /// Tools the provider runs on its side, in its own format (for
    /// Anthropic, `{"type": "web_search_20260318", ...}`). Other providers
    /// ignore them.
    pub server_tools: Vec<Value>,
}

impl Request {
    /// A request with no model chosen yet, for [`crate::Llm::complete`].
    pub fn new(turns: Vec<Turn>) -> Self {
        Self {
            model: String::new(),
            system: None,
            turns,
            max_tokens: 16_000,
            effort: None,
            tools: Vec::new(),
            server_tools: Vec::new(),
        }
    }

    pub fn with_system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }
}

/// Token counts for one call, split the way providers bill them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Prompt tokens not read from the cache.
    pub input: u64,
    /// Prompt tokens read from the cache.
    pub cached_input: u64,
    /// Prompt tokens written to the cache.
    pub cache_write: u64,
    pub output: u64,
}

impl Usage {
    /// Every prompt token, cached or not.
    pub fn prompt_total(&self) -> u64 {
        self.input + self.cached_input + self.cache_write
    }
}

/// Why the model stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// It finished its reply.
    EndTurn,
    /// It ran into `max_tokens`; the reply is cut short.
    MaxTokens,
    /// It declined (Anthropic `refusal`, OpenAI `content_filter`).
    Refusal,
    /// It wants the tools in its reply run before it goes on.
    ToolUse,
    /// The provider paused a long turn of its own tools; send the reply
    /// back as it is to let it go on (Anthropic `pause_turn`).
    Paused,
    /// Anything else, as the provider named it.
    Other(String),
}

/// A finished reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The model that answered, as the provider reports it.
    pub model: String,
    pub text: String,
    pub usage: Usage,
    pub stop: StopReason,
}

/// One piece of a streamed reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delta {
    /// More reply text.
    Text(String),
    /// A complete tool call, once all its input has arrived.
    ToolCall(ToolCall),
    /// The whole reply in the provider's own format, to send back in the
    /// next round of a tool loop. Comes just before `Finished`.
    Raw(Value),
    /// The reply is complete. Always the last item of a stream that worked.
    Finished { usage: Usage, stop: StopReason },
}
