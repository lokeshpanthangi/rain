//! Server-rendered HTML pages.

use askama::Template;
use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
};

use crate::{AppError, AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(home))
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
