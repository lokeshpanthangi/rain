//! Shared types for Rain: messages, events, tool calls and errors.
//!
//! House rule: this crate depends on nothing heavy (no I/O, no Tokio), so the
//! phone-side `rain-core` can reuse every type here.
//!
//! Filled in by plan tasks W1 (ids, users, conversations, messages) and W4
//! (model messages, tool calls, usage). See `docs/PLAN.md`.
