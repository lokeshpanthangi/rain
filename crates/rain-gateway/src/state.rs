use rain_store::SqlitePool;

/// Shared, cheaply cloneable state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: SqlitePool,
    /// Build version shown on pages and in the health check.
    pub version: &'static str,
}

impl AppState {
    pub fn new(db: SqlitePool) -> Self {
        Self {
            db,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}
