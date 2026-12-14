//! Shared types for Rain: messages, events, tool calls and errors.
//!
//! House rule: this crate depends on nothing heavy (no I/O, no Tokio), so the
//! phone-side `rain-core` can reuse every type here.
//!
//! W1 adds the ids, users, conversations and messages. W4 adds model
//! messages, tool calls and usage. See `docs/PLAN.md`.

mod chat;
mod ids;

pub use chat::{Conversation, Message, ParseRoleError, Role, TokenCounts, User};
pub use ids::{ConversationId, IdParseError, MessageId, UserId};
