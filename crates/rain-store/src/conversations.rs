//! The `conversations` table.
//!
//! Every read and change is scoped to the owning user, so a handler that
//! forgets to check ownership still cannot reach someone else's chat.

use rain_types::{Conversation, ConversationId, UserId};
use sqlx::SqlitePool;

use crate::{StoreError, parse_id};

macro_rules! columns {
    () => {
        "id, user_id, title, created_at, updated_at"
    };
}

#[derive(sqlx::FromRow)]
struct ConversationRow {
    id: String,
    user_id: String,
    title: String,
    created_at: String,
    updated_at: String,
}

impl TryFrom<ConversationRow> for Conversation {
    type Error = StoreError;

    fn try_from(row: ConversationRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: parse_id(&row.id)?,
            user_id: parse_id(&row.user_id)?,
            title: row.title,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Start a conversation for `user_id`. The title may be empty.
pub async fn create_conversation(
    pool: &SqlitePool,
    user_id: UserId,
    title: &str,
) -> Result<Conversation, StoreError> {
    let row: ConversationRow = sqlx::query_as(concat!(
        "INSERT INTO conversations (id, user_id, title) VALUES (?, ?, ?) RETURNING ",
        columns!()
    ))
    .bind(ConversationId::new().to_string())
    .bind(user_id.to_string())
    .bind(title)
    .fetch_one(pool)
    .await?;
    row.try_into()
}

/// One of the user's conversations, or `None` if it is missing or not theirs.
pub async fn get_conversation(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConversationId,
) -> Result<Option<Conversation>, StoreError> {
    let row: Option<ConversationRow> = sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM conversations WHERE id = ? AND user_id = ?"
    ))
    .bind(id.to_string())
    .bind(user_id.to_string())
    .fetch_optional(pool)
    .await?;
    row.map(Conversation::try_from).transpose()
}

/// The user's conversations, most recently used first.
pub async fn list_conversations(
    pool: &SqlitePool,
    user_id: UserId,
    limit: u32,
) -> Result<Vec<Conversation>, StoreError> {
    let rows: Vec<ConversationRow> = sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM conversations WHERE user_id = ?
         ORDER BY updated_at DESC, id DESC LIMIT ?"
    ))
    .bind(user_id.to_string())
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(Conversation::try_from).collect()
}

/// Change a conversation's title. Returns `false` if it is missing or not theirs.
pub async fn rename_conversation(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConversationId,
    title: &str,
) -> Result<bool, StoreError> {
    let done = sqlx::query("UPDATE conversations SET title = ? WHERE id = ? AND user_id = ?")
        .bind(title)
        .bind(id.to_string())
        .bind(user_id.to_string())
        .execute(pool)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Delete a conversation and, through the foreign key, all its messages.
/// Returns `false` if it is missing or not theirs.
pub async fn delete_conversation(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConversationId,
) -> Result<bool, StoreError> {
    let done = sqlx::query("DELETE FROM conversations WHERE id = ? AND user_id = ?")
        .bind(id.to_string())
        .bind(user_id.to_string())
        .execute(pool)
        .await?;
    Ok(done.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{connect_in_memory, users::create_user};

    #[tokio::test]
    async fn a_conversation_round_trips() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");

        let convo = create_conversation(&pool, user.id, "Trip plans")
            .await
            .expect("create");
        assert_eq!(convo.user_id, user.id);
        assert_eq!(convo.title, "Trip plans");
        assert_eq!(convo.created_at, convo.updated_at);

        let found = get_conversation(&pool, user.id, convo.id)
            .await
            .expect("get");
        assert_eq!(found, Some(convo));
    }

    #[tokio::test]
    async fn another_users_conversation_is_out_of_reach() {
        let pool = connect_in_memory().await.expect("db");
        let owner = create_user(&pool, "Owner").await.expect("user");
        let other = create_user(&pool, "Other").await.expect("user");
        let convo = create_conversation(&pool, owner.id, "Private")
            .await
            .expect("create");

        assert_eq!(
            get_conversation(&pool, other.id, convo.id)
                .await
                .expect("get"),
            None
        );
        assert!(
            list_conversations(&pool, other.id, 10)
                .await
                .expect("list")
                .is_empty()
        );
        assert!(
            !rename_conversation(&pool, other.id, convo.id, "Mine now")
                .await
                .expect("rename")
        );
        assert!(
            !delete_conversation(&pool, other.id, convo.id)
                .await
                .expect("delete")
        );
        assert!(
            get_conversation(&pool, owner.id, convo.id)
                .await
                .expect("still there")
                .is_some()
        );
    }

    #[tokio::test]
    async fn list_is_newest_first_and_limited() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let mut made = Vec::new();
        for title in ["one", "two", "three"] {
            made.push(
                create_conversation(&pool, user.id, title)
                    .await
                    .expect("create"),
            );
        }

        let titles: Vec<String> = list_conversations(&pool, user.id, 2)
            .await
            .expect("list")
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(titles, ["three", "two"]);
    }

    #[tokio::test]
    async fn rename_and_delete() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "")
            .await
            .expect("create");

        assert!(
            rename_conversation(&pool, user.id, convo.id, "Named")
                .await
                .expect("rename")
        );
        let renamed = get_conversation(&pool, user.id, convo.id)
            .await
            .expect("get")
            .expect("exists");
        assert_eq!(renamed.title, "Named");

        assert!(
            delete_conversation(&pool, user.id, convo.id)
                .await
                .expect("delete")
        );
        assert_eq!(
            get_conversation(&pool, user.id, convo.id)
                .await
                .expect("get"),
            None
        );
    }
}
