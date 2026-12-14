//! Server-rendered HTML pages.
//!
//! The home page is the public face of RAIN. The app pages (chat, memory,
//! routines, settings) share `app.html`, the layout with the side rail on
//! wide screens and the tab bar on phones. They need a signed-in user; for
//! now they are shells that show where each feature will live.

use askama::Template;
use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
};

use crate::{AppError, AppState, auth::CurrentUser};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/chat", get(chat))
        .route("/memory", get(memory))
        .route("/routines", get(routines))
        .route("/settings", get(settings))
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    version: &'static str,
}

async fn home(State(state): State<AppState>) -> Result<Html<String>, AppError> {
    let page = HomePage {
        version: state.version,
    };
    Ok(Html(page.render()?))
}

/// Fields every app page needs: the version for the footer and asset URLs,
/// which rail item to mark as the current page, and the session's CSRF token
/// for forms and htmx.
macro_rules! app_page {
    ($name:ident, $path:literal, $handler:ident, $active:literal) => {
        #[derive(Template)]
        #[template(path = $path)]
        struct $name {
            version: &'static str,
            active: &'static str,
            csrf: String,
        }

        async fn $handler(
            State(state): State<AppState>,
            current: CurrentUser,
        ) -> Result<Html<String>, AppError> {
            let page = $name {
                version: state.version,
                active: $active,
                csrf: current.csrf_token,
            };
            Ok(Html(page.render()?))
        }
    };
}

app_page!(ChatPage, "chat.html", chat, "chat");
app_page!(MemoryPage, "memory.html", memory, "memory");
app_page!(RoutinesPage, "routines.html", routines, "routines");
app_page!(SettingsPage, "settings.html", settings, "settings");

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundPage {
    version: &'static str,
}

/// Fallback for any path no route matched.
pub async fn not_found(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let page = NotFoundPage {
        version: state.version,
    };
    Ok((StatusCode::NOT_FOUND, Html(page.render()?)))
}
