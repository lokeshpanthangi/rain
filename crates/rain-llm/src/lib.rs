//! Model access for RAIN.
//!
//! The wire formats ([`anthropic`] Messages and [`openai`]-compatible chat),
//! a shared [`sse`] parser, the cheap-model-first [`Router`] and the cost
//! meter ([`PriceTable`]) need no HTTP client, so the phone core reuses them.
//! With the default `client` feature this crate also has a small
//! [`Provider`] trait over reqwest and [`Llm`], which ties providers, router
//! and prices together for the server.
//!
//! Tests replay recorded replies with wiremock, so CI never calls a paid API.

pub mod anthropic;
mod cost;
mod error;
#[cfg(feature = "client")]
mod llm;
pub mod openai;
#[cfg(feature = "client")]
mod provider;
mod router;
pub mod sse;
mod types;

pub use cost::{Price, PriceTable};
pub use error::LlmError;
#[cfg(feature = "client")]
pub use llm::{Answer, Llm};
#[cfg(feature = "client")]
pub use provider::{ApiKey, DeltaStream, Provider};
pub use router::{ModelRef, Router, TaskKind};
pub use sse::EventDecoder;
pub use types::{
    Completion, Delta, Effort, Image, Request, StopReason, Tool, ToolCall, ToolResult, Turn,
    TurnRole, Usage,
};
