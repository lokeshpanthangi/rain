//! The chat screen (plan task W3).
//!
//! Every page works as plain HTML forms: sending posts the form and the
//! server redirects back to the conversation. With htmx loaded, the form
//! posts in the background and the server answers with just the new
//! messages, which htmx appends to the list.
//!
//! Until model access lands (W4, W5), the assistant echoes the message back,
//! so the whole flow can be used and tested without a model.

use askama::Template;
use axum::{
    Form, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use rain_store::{
    conversations::{create_conversation, get_conversation, list_conversations},
    messages::{NewMessage, append_message, recent_messages},
};
use rain_types::{Conversation, ConversationId, Message, Role, TokenCounts};
use serde::Deserialize;

use crate::{AppError, AppState, auth::CurrentUser, routes::pages::not_found};

/// How many conversations the side list shows.
const LIST_LIMIT: u32 = 50;
/// How many messages a conversation page shows, newest last.
const PAGE_MESSAGES: u32 = 200;
/// The longest message accepted, in characters.
pub const MAX_MESSAGE_CHARS: usize = 20_000;
/// A new conversation is titled with the start of its first message.
const TITLE_CHARS: usize = 60;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/chat", get(index).post(start))
        .route("/chat/{id}", get(show))
        .route("/chat/{id}/messages", post(send))
}

// ---------- What the templates see ----------

/// One row of the conversation list.
pub struct ConversationLink {
    pub id: String,
    pub title: String,
    pub current: bool,
}

fn display_title(title: &str) -> String {
    if title.is_empty() {
        "Untitled chat".to_owned()
    } else {
        title.to_owned()
    }
}

fn links(
    conversations: Vec<Conversation>,
    current: Option<ConversationId>,
) -> Vec<ConversationLink> {
    conversations
        .into_iter()
        .map(|c| ConversationLink {
            current: Some(c.id) == current,
            id: c.id.to_string(),
            title: display_title(&c.title),
        })
        .collect()
}

/// One message as shown on the page.
pub struct MessageView {
    pub id: String,
    pub from_user: bool,
    pub who: &'static str,
    pub content: String,
}

impl From<Message> for MessageView {
    fn from(m: Message) -> Self {
        let (from_user, who) = match m.role {
            Role::User => (true, "You"),
            Role::Assistant => (false, "RAIN"),
            Role::Tool => (false, "Tool"),
            Role::System => (false, "System"),
        };
        Self {
            id: m.id.to_string(),
            from_user,
            who,
            content: m.content,
        }
    }
}

#[derive(Template)]
#[template(path = "chat.html")]
struct ChatPage {
    version: &'static str,
    active: &'static str,
    csrf: String,
    conversations: Vec<ConversationLink>,
    /// `None` on the chat index, where the composer starts a new chat.
    conversation: Option<ConversationView>,
    messages: Vec<MessageView>,
    draft: String,
    error: Option<&'static str>,
}

struct ConversationView {
    id: String,
    title: String,
}

#[derive(Template)]
#[template(path = "partials/messages.html")]
struct MessagesFragment {
    messages: Vec<MessageView>,
}

// ---------- Handlers ----------

async fn index(State(state): State<AppState>, current: CurrentUser) -> Result<Response, AppError> {
    render_page(&state, current, None, String::new(), None, StatusCode::OK).await
}

async fn show(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    let Some(conversation) = owned_conversation(&state, &current, &id).await? else {
        return not_found(State(state))
            .await
            .map(IntoResponse::into_response);
    };
    render_page(
        &state,
        current,
        Some(conversation),
        String::new(),
        None,
        StatusCode::OK,
    )
    .await
}

#[derive(Debug, Deserialize)]
struct MessageForm {
    message: String,
}

/// Start a new conversation with its first message.
async fn start(
    State(state): State<AppState>,
    current: CurrentUser,
    Form(form): Form<MessageForm>,
) -> Result<Response, AppError> {
    let text = form.message.trim();
    if let Some(problem) = message_problem(text) {
        return render_page(
            &state,
            current,
            None,
            form.message,
            Some(problem),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }
    let conversation = create_conversation(&state.db, current.user.id, &title_from(text)).await?;
    exchange(&state, conversation.id, text).await?;
    Ok(Redirect::to(&format!("/chat/{}#latest", conversation.id)).into_response())
}

/// Add a message to a conversation.
async fn send(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
    headers: HeaderMap,
    Form(form): Form<MessageForm>,
) -> Result<Response, AppError> {
    let from_htmx = headers.contains_key("hx-request");
    let Some(conversation) = owned_conversation(&state, &current, &id).await? else {
        return not_found(State(state))
            .await
            .map(IntoResponse::into_response);
    };
    let text = form.message.trim();
    if let Some(problem) = message_problem(text) {
        if from_htmx {
            // Keep what they typed; say what's wrong without moving them.
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, problem).into_response());
        }
        return render_page(
            &state,
            current,
            Some(conversation),
            form.message,
            Some(problem),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }

    let new = exchange(&state, conversation.id, text).await?;
    if from_htmx {
        let fragment = MessagesFragment {
            messages: new.into_iter().map(MessageView::from).collect(),
        };
        return Ok(Html(fragment.render()?).into_response());
    }
    Ok(Redirect::to(&format!("/chat/{}#latest", conversation.id)).into_response())
}

// ---------- Helpers ----------

/// The conversation named in the URL, if the id is valid and it is theirs.
async fn owned_conversation(
    state: &AppState,
    current: &CurrentUser,
    id: &str,
) -> Result<Option<Conversation>, AppError> {
    let Ok(id) = id.parse::<ConversationId>() else {
        return Ok(None);
    };
    Ok(get_conversation(&state.db, current.user.id, id).await?)
}

fn message_problem(text: &str) -> Option<&'static str> {
    if text.is_empty() {
        Some("Write a message first.")
    } else if text.chars().count() > MAX_MESSAGE_CHARS {
        Some("That message is too long. Keep it under 20,000 characters.")
    } else {
        None
    }
}

/// The first line of a message, cut to a short title at a word break.
fn title_from(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE_CHARS).collect();
    let cut = match cut.rfind(' ') {
        Some(space) if space > TITLE_CHARS / 2 => &cut[..space],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end())
}

/// Store the user's message and the reply. Until W4 the reply is an echo.
async fn exchange(
    state: &AppState,
    conversation_id: ConversationId,
    text: &str,
) -> Result<Vec<Message>, AppError> {
    let asked = append_message(
        &state.db,
        NewMessage {
            conversation_id,
            role: Role::User,
            content: text,
            tokens: TokenCounts::default(),
        },
    )
    .await?;
    let reply = echo_reply(text);
    let answered = append_message(
        &state.db,
        NewMessage {
            conversation_id,
            role: Role::Assistant,
            content: &reply,
            tokens: TokenCounts::default(),
        },
    )
    .await?;
    Ok(vec![asked, answered])
}

/// The stand-in reply until RAIN talks to a model.
pub fn echo_reply(text: &str) -> String {
    format!(
        "You said: {text}\n\nI repeat messages back for now. Real replies arrive once a model is connected."
    )
}

async fn render_page(
    state: &AppState,
    current: CurrentUser,
    conversation: Option<Conversation>,
    draft: String,
    error: Option<&'static str>,
    status: StatusCode,
) -> Result<Response, AppError> {
    let current_id = conversation.as_ref().map(|c| c.id);
    let conversations = list_conversations(&state.db, current.user.id, LIST_LIMIT).await?;
    let messages = match current_id {
        Some(id) => recent_messages(&state.db, id, PAGE_MESSAGES)
            .await?
            .into_iter()
            .map(MessageView::from)
            .collect(),
        None => Vec::new(),
    };
    let page = ChatPage {
        version: state.version,
        active: "chat",
        csrf: current.csrf_token,
        conversations: links(conversations, current_id),
        conversation: conversation.map(|c| ConversationView {
            id: c.id.to_string(),
            title: display_title(&c.title),
        }),
        messages,
        draft,
        error,
    };
    Ok((status, Html(page.render()?)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_the_start_of_the_first_line() {
        assert_eq!(title_from("Plan a trip\nwith details"), "Plan a trip");
        let long = "Find me a quiet place for lunch near the office on Thursday with outdoor seats";
        let title = title_from(long);
        assert!(title.ends_with('…'));
        assert!(title.chars().count() <= TITLE_CHARS + 1);
        assert!(long.starts_with(title.trim_end_matches('…')));
    }

    #[test]
    fn empty_and_huge_messages_are_refused() {
        assert!(message_problem("").is_some());
        assert!(message_problem(&"a".repeat(MAX_MESSAGE_CHARS + 1)).is_some());
        assert!(message_problem("hello").is_none());
    }
}
