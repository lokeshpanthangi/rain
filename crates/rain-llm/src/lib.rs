//! Model access for RAIN.
//!
//! A small [`Provider`] trait over reqwest with two wire formats
//! ([`anthropic`] Messages and [`openai`]-compatible chat), a shared SSE
//! parser, the cheap-model-first [`Router`] and a per-call cost meter
//! ([`PriceTable`]). [`Llm`] ties them together for the server.
//!
//! Tests replay recorded replies with wiremock, so CI never calls a paid API.

pub mod anthropic;
mod cost;
mod error;
mod llm;
pub mod openai;
mod provider;
mod router;
pub mod sse;
mod types;

pub use cost::PriceTable;
pub use error::LlmError;
pub use llm::{Answer, Llm};
pub use provider::{ApiKey, DeltaStream, Provider};
pub use router::{ModelRef, Router, TaskKind};
pub use types::{Completion, Delta, Effort, Request, StopReason, Turn, TurnRole, Usage};
