//! Logins and sign-in sessions.
//!
//! This module only stores things. Hashing passwords and making tokens
//! happen in `rain-gateway`; what arrives here is already a hash.

use rain_types::{User, UserId};
use sqlx::SqlitePool;

use crate::{StoreError, parse_id};

/// A session ends after this many days without use.
pub const SESSION_IDLE_DAYS: u32 = 30;

/// A user's password hash, looked up by username for sign-in.
#[derive(Debug, Clone)]
pub struct Login {
    pub user_id: UserId,
    pub password_hash: String,
}

/// A live session and the user it belongs to.
#[derive(Debug, Clone)]
pub struct SessionRecord {
    pub user: User,
    pub csrf_token: String,
    pub last_seen_at: String,
}

/// What a new account needs.
#[derive(Debug, Clone, Copy)]
pub struct NewAccount<'a> {
    pub display_name: &'a str,
    pub username: &'a str,
    pub password_hash: &'a str,
}

fn idle_cutoff_modifier() -> String {
    format!("-{SESSION_IDLE_DAYS} days")
}

/// Create the first account, the owner, only if there are no users yet.
///
/// Returns `None` when someone already exists, so two people racing through
/// the setup page can't both become the owner: the check and the insert are
/// one statement.
pub async fn create_first_owner(
    pool: &SqlitePool,
    account: NewAccount<'_>,
) -> Result<Option<User>, StoreError> {
    let id = UserId::new();
    let mut tx = pool.begin().await?;
    let row: Option<(String,)> = sqlx::query_as(
        "INSERT INTO users (id, display_name)
         SELECT ?, ? WHERE NOT EXISTS (SELECT 1 FROM users)
         RETURNING created_at",
    )
    .bind(id.to_string())
    .bind(account.display_name)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((created_at,)) = row else {
        return Ok(None);
    };
    insert_login(&mut tx, id, account).await?;
    tx.commit().await?;
    Ok(Some(User {
        id,
        display_name: account.display_name.to_owned(),
        created_at,
    }))
}

/// Create an account whether or not others exist (the admin CLI, W11).
/// Fails if the username is taken.
pub async fn create_account(
    pool: &SqlitePool,
    account: NewAccount<'_>,
) -> Result<User, StoreError> {
    let id = UserId::new();
    let mut tx = pool.begin().await?;
    let (created_at,): (String,) =
        sqlx::query_as("INSERT INTO users (id, display_name) VALUES (?, ?) RETURNING created_at")
            .bind(id.to_string())
            .bind(account.display_name)
            .fetch_one(&mut *tx)
            .await?;
    insert_login(&mut tx, id, account).await?;
    tx.commit().await?;
    Ok(User {
        id,
        display_name: account.display_name.to_owned(),
        created_at,
    })
}

async fn insert_login(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: UserId,
    account: NewAccount<'_>,
) -> Result<(), StoreError> {
    sqlx::query("INSERT INTO logins (user_id, username, password_hash) VALUES (?, ?, ?)")
        .bind(user_id.to_string())
        .bind(account.username)
        .bind(account.password_hash)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// The login for a username. Usernames match without regard to case.
pub async fn find_login(pool: &SqlitePool, username: &str) -> Result<Option<Login>, StoreError> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT user_id, password_hash FROM logins WHERE username = ?")
            .bind(username)
            .fetch_optional(pool)
            .await?;
    row.map(|(user_id, password_hash)| {
        Ok(Login {
            user_id: parse_id(&user_id)?,
            password_hash,
        })
    })
    .transpose()
}

/// Replace a user's password hash and sign them out everywhere.
/// Returns `false` if the user has no login.
pub async fn set_password_hash(
    pool: &SqlitePool,
    user_id: UserId,
    password_hash: &str,
) -> Result<bool, StoreError> {
    let mut tx = pool.begin().await?;
    let done = sqlx::query(
        "UPDATE logins SET password_hash = ?,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE user_id = ?",
    )
    .bind(password_hash)
    .bind(user_id.to_string())
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(user_id.to_string())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected() == 1)
}

/// Store a new session.
pub async fn create_session(
    pool: &SqlitePool,
    token_hash: &str,
    user_id: UserId,
    csrf_token: &str,
) -> Result<(), StoreError> {
    sqlx::query("INSERT INTO sessions (token_hash, user_id, csrf_token) VALUES (?, ?, ?)")
        .bind(token_hash)
        .bind(user_id.to_string())
        .bind(csrf_token)
        .execute(pool)
        .await?;
    Ok(())
}

/// The live session for a token hash, or `None` if it is unknown or has
/// been idle too long. Marks the session as used (at most once an hour, to
/// keep writes down).
pub async fn find_session(
    pool: &SqlitePool,
    token_hash: &str,
) -> Result<Option<SessionRecord>, StoreError> {
    let row: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT u.id, u.display_name, u.created_at, s.csrf_token, s.last_seen_at
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?
           AND s.last_seen_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)",
    )
    .bind(token_hash)
    .bind(idle_cutoff_modifier())
    .fetch_optional(pool)
    .await?;
    let Some((id, display_name, created_at, csrf_token, last_seen_at)) = row else {
        return Ok(None);
    };
    sqlx::query(
        "UPDATE sessions SET last_seen_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE token_hash = ?
           AND last_seen_at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour')",
    )
    .bind(token_hash)
    .execute(pool)
    .await?;
    Ok(Some(SessionRecord {
        user: User {
            id: parse_id(&id)?,
            display_name,
            created_at,
        },
        csrf_token,
        last_seen_at,
    }))
}

/// End one session (signing out).
pub async fn delete_session(pool: &SqlitePool, token_hash: &str) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

/// Remove sessions that have been idle too long. Returns how many went.
pub async fn delete_idle_sessions(pool: &SqlitePool) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "DELETE FROM sessions
         WHERE last_seen_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)",
    )
    .bind(idle_cutoff_modifier())
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{connect_in_memory, users::count_users};

    fn account<'a>(username: &'a str) -> NewAccount<'a> {
        NewAccount {
            display_name: "Owner",
            username,
            password_hash: "$argon2id$fake",
        }
    }

    async fn age_session(pool: &SqlitePool, token_hash: &str, modifier: &str) {
        sqlx::query(
            "UPDATE sessions
             SET last_seen_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)
             WHERE token_hash = ?",
        )
        .bind(modifier)
        .bind(token_hash)
        .execute(pool)
        .await
        .expect("age session");
    }

    #[tokio::test]
    async fn only_the_first_account_can_be_the_owner() {
        let pool = connect_in_memory().await.expect("db");
        let owner = create_first_owner(&pool, account("owner"))
            .await
            .expect("create")
            .expect("first one wins");
        assert_eq!(owner.display_name, "Owner");

        let second = create_first_owner(&pool, account("intruder"))
            .await
            .expect("create");
        assert!(second.is_none());
        assert_eq!(count_users(&pool).await.expect("count"), 1);
        assert!(find_login(&pool, "intruder").await.expect("find").is_none());
    }

    #[tokio::test]
    async fn usernames_match_without_case_and_are_unique() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_account(&pool, account("Owner"))
            .await
            .expect("create");

        let login = find_login(&pool, "OWNER")
            .await
            .expect("find")
            .expect("exists");
        assert_eq!(login.user_id, user.id);
        assert_eq!(login.password_hash, "$argon2id$fake");

        assert!(create_account(&pool, account("owner")).await.is_err());
        // The failed insert left no half-made user behind.
        assert_eq!(count_users(&pool).await.expect("count"), 1);
    }

    #[tokio::test]
    async fn a_session_finds_its_user_until_it_ends() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_account(&pool, account("owner"))
            .await
            .expect("create");
        create_session(&pool, "hash-1", user.id, "csrf-1")
            .await
            .expect("session");

        let found = find_session(&pool, "hash-1")
            .await
            .expect("find")
            .expect("live");
        assert_eq!(found.user, user);
        assert_eq!(found.csrf_token, "csrf-1");
        assert!(find_session(&pool, "other").await.expect("find").is_none());

        delete_session(&pool, "hash-1").await.expect("delete");
        assert!(find_session(&pool, "hash-1").await.expect("find").is_none());
    }

    #[tokio::test]
    async fn an_idle_session_expires_and_a_used_one_is_kept_fresh() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_account(&pool, account("owner"))
            .await
            .expect("create");
        create_session(&pool, "old", user.id, "c").await.expect("s");
        create_session(&pool, "recent", user.id, "c")
            .await
            .expect("s");
        age_session(&pool, "old", "-31 days").await;
        age_session(&pool, "recent", "-2 hours").await;

        assert!(find_session(&pool, "old").await.expect("find").is_none());

        let before = find_session(&pool, "recent")
            .await
            .expect("find")
            .expect("live")
            .last_seen_at;
        let after = find_session(&pool, "recent")
            .await
            .expect("find")
            .expect("live")
            .last_seen_at;
        assert!(after > before, "using a session moves last_seen_at");

        assert_eq!(delete_idle_sessions(&pool).await.expect("sweep"), 1);
        assert!(find_session(&pool, "recent").await.expect("find").is_some());
    }

    #[tokio::test]
    async fn a_new_password_signs_the_user_out_everywhere() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_account(&pool, account("owner"))
            .await
            .expect("create");
        create_session(&pool, "phone", user.id, "c")
            .await
            .expect("s");
        create_session(&pool, "laptop", user.id, "c")
            .await
            .expect("s");

        assert!(
            set_password_hash(&pool, user.id, "$argon2id$new")
                .await
                .expect("set")
        );
        assert!(find_session(&pool, "phone").await.expect("find").is_none());
        assert!(find_session(&pool, "laptop").await.expect("find").is_none());
        let login = find_login(&pool, "owner")
            .await
            .expect("find")
            .expect("exists");
        assert_eq!(login.password_hash, "$argon2id$new");
    }
}
