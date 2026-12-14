//! SQLite storage for Rain.
//!
//! One SQLite file per deployment, in WAL mode, with foreign keys on.
//! Migrations live in `crates/rain-store/migrations/` and are compiled into the
//! binary, so the server brings its own schema up to date on start.
//!
//! Data access goes in modules here (one per table group) so no other crate
//! writes SQL: [`users`], [`conversations`] and [`messages`] (plan task W1),
//! [`auth`] for logins and sessions (W2), and [`usage`] for model calls (W4). Queries use `sqlx::query`/`query_as` with runtime checking for
//! now, so building never needs a live database.

pub mod auth;
pub mod conversations;
pub mod messages;
pub mod usage;
pub mod users;

use std::{path::Path, str::FromStr, time::Duration};

use sqlx::{
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

pub use sqlx::SqlitePool;

/// The migrations embedded at compile time.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Storage failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("stored data is not valid: {0}")]
    Corrupt(String),
    #[error("could not create the database folder {path}: {source}")]
    CreateDir {
        path: String,
        source: std::io::Error,
    },
}

/// Read an id column back into its typed id.
fn parse_id<T>(text: &str) -> Result<T, StoreError>
where
    T: FromStr<Err = rain_types::IdParseError>,
{
    text.parse()
        .map_err(|e: rain_types::IdParseError| StoreError::Corrupt(e.to_string()))
}

/// Pool settings, kept separate from `rain-config` so this crate stays small.
#[derive(Debug, Clone)]
pub struct StoreOptions {
    pub url: String,
    pub max_connections: u32,
}

/// Open (creating if needed) the database and return a pool.
///
/// Creates the parent folder of a file database, turns on WAL and foreign
/// keys, and sets a busy timeout so concurrent writers wait instead of failing.
pub async fn connect(opts: &StoreOptions) -> Result<SqlitePool, StoreError> {
    let connect = SqliteConnectOptions::from_str(&opts.url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    if let Some(parent) = Path::new(connect.get_filename()).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| StoreError::CreateDir {
            path: parent.display().to_string(),
            source,
        })?;
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(opts.max_connections)
        .connect_with(connect)
        .await?;
    Ok(pool)
}

/// Bring the schema up to date.
pub async fn migrate(pool: &SqlitePool) -> Result<(), StoreError> {
    MIGRATOR.run(pool).await?;
    tracing::info!(
        migrations = MIGRATOR.iter().count(),
        "database schema up to date"
    );
    Ok(())
}

/// A cheap round trip, used by the health check.
pub async fn ping(pool: &SqlitePool) -> Result<(), StoreError> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}

/// An in-memory database with migrations applied, for tests.
///
/// Uses a single connection, because each SQLite `:memory:` connection is its
/// own separate database.
pub async fn connect_in_memory() -> Result<SqlitePool, StoreError> {
    let connect = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(connect)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_apply_to_a_fresh_database() {
        let pool = connect_in_memory().await.expect("in-memory db");
        ping(&pool).await.expect("ping");
        let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM app_settings")
            .fetch_one(&pool)
            .await
            .expect("app_settings exists");
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn file_database_is_created_with_its_folder() {
        let dir = std::env::temp_dir().join(format!("rain-store-test-{}", std::process::id()));
        let url = format!("sqlite://{}/nested/rain.db", dir.display());
        let pool = connect(&StoreOptions {
            url,
            max_connections: 2,
        })
        .await
        .expect("file db");
        migrate(&pool).await.expect("migrate");
        migrate(&pool).await.expect("migrating twice is a no-op");
        pool.close().await;
        assert!(dir.join("nested/rain.db").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
