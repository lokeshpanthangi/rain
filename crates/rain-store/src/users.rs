//! The `users` table.

use rain_types::{User, UserId};
use sqlx::SqlitePool;

use crate::{StoreError, parse_id};

#[derive(sqlx::FromRow)]
struct UserRow {
    id: String,
    display_name: String,
    created_at: String,
}

impl TryFrom<UserRow> for User {
    type Error = StoreError;

    fn try_from(row: UserRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: parse_id(&row.id)?,
            display_name: row.display_name,
            created_at: row.created_at,
        })
    }
}

/// Add a user and return it.
pub async fn create_user(pool: &SqlitePool, display_name: &str) -> Result<User, StoreError> {
    let id = UserId::new();
    let row: UserRow = sqlx::query_as(
        "INSERT INTO users (id, display_name) VALUES (?, ?)
         RETURNING id, display_name, created_at",
    )
    .bind(id.to_string())
    .bind(display_name)
    .fetch_one(pool)
    .await?;
    row.try_into()
}

/// One user, if they exist.
pub async fn get_user(pool: &SqlitePool, id: UserId) -> Result<Option<User>, StoreError> {
    let row: Option<UserRow> =
        sqlx::query_as("SELECT id, display_name, created_at FROM users WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(pool)
            .await?;
    row.map(User::try_from).transpose()
}

/// How many users exist. The first-run setup page only works while this is 0.
pub async fn count_users(pool: &SqlitePool) -> Result<i64, StoreError> {
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect_in_memory;

    #[tokio::test]
    async fn a_user_round_trips() {
        let pool = connect_in_memory().await.expect("db");
        assert_eq!(count_users(&pool).await.expect("count"), 0);

        let user = create_user(&pool, "Owner").await.expect("create");
        assert_eq!(user.display_name, "Owner");
        assert_eq!(user.created_at.len(), "2026-12-14T09:30:00.123Z".len());

        let found = get_user(&pool, user.id).await.expect("get");
        assert_eq!(found, Some(user));
        assert_eq!(count_users(&pool).await.expect("count"), 1);
    }

    #[tokio::test]
    async fn a_missing_user_is_none() {
        let pool = connect_in_memory().await.expect("db");
        assert_eq!(get_user(&pool, UserId::new()).await.expect("get"), None);
    }
}
