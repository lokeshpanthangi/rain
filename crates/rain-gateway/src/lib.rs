//! Rain's HTTP gateway.
//!
//! Everything a browser (and later the phone app) talks to goes through the
//! router built here. Pages are rendered on the server with Askama templates
//! from `templates/`; interactivity will come from htmx attributes, so there is
//! no JavaScript build step.
//!
//! Layout:
//! - `routes/`  one module per area of the site (pages, health, later chat,
//!   approvals, memory, settings).
//! - `templates/`  Askama templates; `base.html` is the shared layout.
//! - `static/`  CSS (and later the vendored htmx file), compiled into the binary.
//! - `auth.rs`, `csrf.rs`, `limiter.rs`  sign-in, sessions, CSRF checks and the
//!   sign-in rate limit (plan task W2).

pub mod auth;
mod csrf;
mod error;
mod limiter;
mod routes;
mod state;

use std::time::Duration;

use axum::{Router, http::StatusCode, middleware};
use tower_http::{timeout::TimeoutLayer, trace::TraceLayer};

pub use error::AppError;
pub use state::{AppState, AuthSettings, AuthState};

/// How long a request may run before the server gives up on it.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Build the full router with shared middleware.
pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(routes::pages::router())
        .merge(routes::auth::router())
        .merge(routes::chat::router())
        .merge(routes::health::router())
        .merge(routes::assets::router())
        .fallback(routes::pages::not_found)
        .layer(middleware::from_fn_with_state(state.clone(), csrf::protect))
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .with_state(state)
}
