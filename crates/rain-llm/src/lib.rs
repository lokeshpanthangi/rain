//! Model access for Rain.
//!
//! Planned contents (plan task W4): a small `Provider` trait over reqwest with
//! two wire formats (Anthropic Messages and OpenAI-compatible chat), an SSE
//! stream parser, the cheap-model-first router and a per-call cost meter.
//! Tests replay recorded replies with wiremock, so CI never calls a paid API.
