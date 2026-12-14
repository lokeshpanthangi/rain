//! Provider-neutral request and reply types.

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
}

impl Turn {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::User,
            text: text.into(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: TurnRole::Assistant,
            text: text.into(),
        }
    }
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
    /// The reply is complete. Always the last item of a stream that worked.
    Finished { usage: Usage, stop: StopReason },
}
