//! The `messages` table.

use rain_types::{ConversationId, Message, MessageId, Role, TokenCounts};
use sqlx::SqlitePool;

use crate::{StoreError, parse_id};

macro_rules! columns {
    () => {
        "id, conversation_id, role, content, input_tokens, output_tokens, created_at"
    };
}

#[derive(sqlx::FromRow)]
struct MessageRow {
    id: String,
    conversation_id: String,
    role: String,
    content: String,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    created_at: String,
}

fn tokens_from_db(value: Option<i64>) -> Result<Option<u32>, StoreError> {
    value
        .map(|n| {
            u32::try_from(n)
                .map_err(|_| StoreError::Corrupt(format!("token count {n} is out of range")))
        })
        .transpose()
}

impl TryFrom<MessageRow> for Message {
    type Error = StoreError;

    fn try_from(row: MessageRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: parse_id(&row.id)?,
            conversation_id: parse_id(&row.conversation_id)?,
            role: row
                .role
                .parse::<Role>()
                .map_err(|e| StoreError::Corrupt(e.to_string()))?,
            content: row.content,
            tokens: TokenCounts {
                input: tokens_from_db(row.input_tokens)?,
                output: tokens_from_db(row.output_tokens)?,
            },
            created_at: row.created_at,
        })
    }
}

/// A message to be added to a conversation.
#[derive(Debug, Clone)]
pub struct NewMessage<'a> {
    pub conversation_id: ConversationId,
    pub role: Role,
    pub content: &'a str,
    pub tokens: TokenCounts,
}

/// Add a message to a conversation and move the conversation's `updated_at`
/// to the message's time, in one transaction.
///
/// Callers check that the conversation belongs to the signed-in user first
/// (with `get_conversation`). A missing conversation fails on the foreign key.
pub async fn append_message(
    pool: &SqlitePool,
    message: NewMessage<'_>,
) -> Result<Message, StoreError> {
    let mut tx = pool.begin().await?;
    let row: MessageRow = sqlx::query_as(concat!(
        "INSERT INTO messages
             (id, conversation_id, role, content, input_tokens, output_tokens)
         VALUES (?, ?, ?, ?, ?, ?)
         RETURNING ",
        columns!()
    ))
    .bind(MessageId::new().to_string())
    .bind(message.conversation_id.to_string())
    .bind(message.role.as_str())
    .bind(message.content)
    .bind(message.tokens.input.map(i64::from))
    .bind(message.tokens.output.map(i64::from))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE conversations SET updated_at = ? WHERE id = ?")
        .bind(&row.created_at)
        .bind(&row.conversation_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    row.try_into()
}

/// The last `limit` messages of a conversation, oldest first, ready to show
/// or to send to a model.
pub async fn recent_messages(
    pool: &SqlitePool,
    conversation_id: ConversationId,
    limit: u32,
) -> Result<Vec<Message>, StoreError> {
    let rows: Vec<MessageRow> = sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM (
             SELECT seq, ",
        columns!(),
        " FROM messages
             WHERE conversation_id = ?
             ORDER BY seq DESC LIMIT ?
         ) ORDER BY seq ASC"
    ))
    .bind(conversation_id.to_string())
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(Message::try_from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connect_in_memory,
        conversations::{create_conversation, delete_conversation, get_conversation},
        users::create_user,
    };

    fn text(conversation_id: ConversationId, role: Role, content: &str) -> NewMessage<'_> {
        NewMessage {
            conversation_id,
            role,
            content,
            tokens: TokenCounts::default(),
        }
    }

    async fn fts_hits(pool: &SqlitePool, word: &str) -> i64 {
        let (n,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM messages_fts WHERE messages_fts MATCH ?")
                .bind(word)
                .fetch_one(pool)
                .await
                .expect("fts query");
        n
    }

    #[tokio::test]
    async fn a_message_round_trips_and_moves_the_conversation_forward() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("convo");

        let reply = append_message(
            &pool,
            NewMessage {
                conversation_id: convo.id,
                role: Role::Assistant,
                content: "Hello there",
                tokens: TokenCounts {
                    input: Some(120),
                    output: Some(7),
                },
            },
        )
        .await
        .expect("append");
        assert_eq!(reply.role, Role::Assistant);
        assert_eq!(reply.content, "Hello there");
        assert_eq!(reply.tokens.input, Some(120));
        assert_eq!(reply.tokens.output, Some(7));

        let stored = recent_messages(&pool, convo.id, 10).await.expect("recent");
        assert_eq!(stored, vec![reply.clone()]);

        let moved = get_conversation(&pool, user.id, convo.id)
            .await
            .expect("get")
            .expect("exists");
        assert_eq!(moved.updated_at, reply.created_at);
    }

    #[tokio::test]
    async fn recent_messages_are_the_last_ones_oldest_first() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("convo");
        for word in ["one", "two", "three", "four"] {
            append_message(&pool, text(convo.id, Role::User, word))
                .await
                .expect("append");
        }

        let last_two: Vec<String> = recent_messages(&pool, convo.id, 2)
            .await
            .expect("recent")
            .into_iter()
            .map(|m| m.content)
            .collect();
        assert_eq!(last_two, ["three", "four"]);
    }

    #[tokio::test]
    async fn appending_to_a_missing_conversation_fails() {
        let pool = connect_in_memory().await.expect("db");
        let result = append_message(&pool, text(ConversationId::new(), Role::User, "hi")).await;
        assert!(matches!(result, Err(StoreError::Database(_))));
    }

    #[tokio::test]
    async fn deleting_a_conversation_removes_its_messages_and_their_search_entries() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let keep = create_conversation(&pool, user.id, "keep")
            .await
            .expect("convo");
        let drop = create_conversation(&pool, user.id, "drop")
            .await
            .expect("convo");
        append_message(&pool, text(keep.id, Role::User, "monsoon umbrella"))
            .await
            .expect("append");
        append_message(&pool, text(drop.id, Role::User, "monsoon raincoat"))
            .await
            .expect("append");
        assert_eq!(fts_hits(&pool, "monsoon").await, 2);

        assert!(
            delete_conversation(&pool, user.id, drop.id)
                .await
                .expect("delete")
        );

        let (left,): (i64,) = sqlx::query_as("SELECT count(*) FROM messages")
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!(left, 1);
        assert_eq!(fts_hits(&pool, "monsoon").await, 1);
        assert_eq!(fts_hits(&pool, "raincoat").await, 0);
        assert_eq!(fts_hits(&pool, "umbrella").await, 1);
    }

    #[tokio::test]
    async fn deleting_a_user_removes_their_conversations_and_messages() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("convo");
        append_message(&pool, text(convo.id, Role::User, "hello"))
            .await
            .expect("append");

        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user.id.to_string())
            .execute(&pool)
            .await
            .expect("delete user");

        let (convos,): (i64,) = sqlx::query_as("SELECT count(*) FROM conversations")
            .fetch_one(&pool)
            .await
            .expect("count");
        let (messages,): (i64,) = sqlx::query_as("SELECT count(*) FROM messages")
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!((convos, messages), (0, 0));
    }

    #[tokio::test]
    async fn search_index_follows_edited_text() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("convo");
        let msg = append_message(&pool, text(convo.id, Role::User, "café visit"))
            .await
            .expect("append");
        // Accents are folded, so "cafe" finds "café".
        assert_eq!(fts_hits(&pool, "cafe").await, 1);

        sqlx::query("UPDATE messages SET content = 'library visit' WHERE id = ?")
            .bind(msg.id.to_string())
            .execute(&pool)
            .await
            .expect("edit");
        assert_eq!(fts_hits(&pool, "cafe").await, 0);
        assert_eq!(fts_hits(&pool, "library").await, 1);
    }

    #[tokio::test]
    async fn the_database_rejects_an_unknown_role() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("convo");
        let result = sqlx::query(
            "INSERT INTO messages (id, conversation_id, role, content) VALUES (?, ?, 'robot', 'x')",
        )
        .bind(MessageId::new().to_string())
        .bind(convo.id.to_string())
        .execute(&pool)
        .await;
        assert!(result.is_err());
    }
}
