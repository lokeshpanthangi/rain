use std::{fmt, sync::Arc};

use rain_store::SqlitePool;

use crate::{auth::new_setup_code, limiter::LoginLimiter};

/// Shared, cheaply cloneable state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: SqlitePool,
    /// Build version shown on pages and in the health check.
    pub version: &'static str,
    pub auth: Arc<AuthState>,
}

/// Settings that change how sign-in behaves, from `rain-config`.
#[derive(Debug, Clone, Copy)]
pub struct AuthSettings {
    /// Mark the session cookie `Secure` and give it the `__Host-` prefix.
    pub secure_cookies: bool,
    /// Trust the last `X-Forwarded-For` entry as the client's address.
    pub trust_forwarded_for: bool,
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            secure_cookies: true,
            trust_forwarded_for: false,
        }
    }
}

/// Sign-in state that lives as long as the process.
pub struct AuthState {
    pub settings: AuthSettings,
    /// Needed on the first-run setup page. Made fresh each start and written
    /// to the server log while no account exists, so only someone who can
    /// read the server's log can claim a new server.
    setup_code: String,
    pub limiter: LoginLimiter,
}

impl AuthState {
    pub fn setup_code(&self) -> &str {
        &self.setup_code
    }
}

impl fmt::Debug for AuthState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthState")
            .field("settings", &self.settings)
            .field("setup_code", &"(hidden)")
            .finish_non_exhaustive()
    }
}

impl AppState {
    pub fn new(db: SqlitePool) -> Self {
        Self::with_settings(db, AuthSettings::default())
    }

    pub fn with_settings(db: SqlitePool, settings: AuthSettings) -> Self {
        Self {
            db,
            version: env!("CARGO_PKG_VERSION"),
            auth: Arc::new(AuthState {
                settings,
                setup_code: new_setup_code(),
                limiter: LoginLimiter::default(),
            }),
        }
    }
}
