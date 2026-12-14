//! Cheap model first; the strong model only for work that needs it.

use std::fmt;
use std::str::FromStr;

use crate::error::LlmError;

/// A model at a provider, written `provider/model`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl FromStr for ModelRef {
    type Err = LlmError;

    /// Splits at the first `/`, so `openai/meta-llama/llama-4` works for
    /// servers whose model names hold slashes.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().split_once('/') {
            Some((provider, model)) if !provider.is_empty() && !model.is_empty() => Ok(Self {
                provider: provider.to_owned(),
                model: model.to_owned(),
            }),
            _ => Err(LlmError::BadModelRef(s.to_owned())),
        }
    }
}

impl fmt::Display for ModelRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)
    }
}

/// What a call is for, which decides the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    /// Ordinary replies.
    Chat,
    /// Breaking a job into steps.
    Planning,
    /// A long piece of writing.
    LongWriting,
    /// A run expected to take many tool calls.
    ManyToolSteps,
}

impl TaskKind {
    fn needs_strong_model(self) -> bool {
        !matches!(self, Self::Chat)
    }
}

/// Picks the model for each call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Router {
    pub cheap: ModelRef,
    pub strong: ModelRef,
}

impl Router {
    pub fn pick(&self, task: TaskKind) -> &ModelRef {
        if task.needs_strong_model() {
            &self.strong
        } else {
            &self.cheap
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_refs_parse_at_the_first_slash() {
        let r: ModelRef = "openai/meta-llama/llama-4".parse().expect("ref");
        assert_eq!(r.provider, "openai");
        assert_eq!(r.model, "meta-llama/llama-4");
        assert_eq!(r.to_string(), "openai/meta-llama/llama-4");
        for bad in ["claude", "/x", "x/", ""] {
            assert!(bad.parse::<ModelRef>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_chat_uses_the_cheap_model() {
        let router = Router {
            cheap: "a/cheap".parse().expect("cheap"),
            strong: "a/strong".parse().expect("strong"),
        };
        assert_eq!(router.pick(TaskKind::Chat).model, "cheap");
        for task in [
            TaskKind::Planning,
            TaskKind::LongWriting,
            TaskKind::ManyToolSteps,
        ] {
            assert_eq!(router.pick(task).model, "strong");
        }
    }
}
