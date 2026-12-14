use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};

/// Errors a handler can return. Each maps to a status code; details are
/// logged, never shown to the browser.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("template failed to render: {0}")]
    Render(#[from] askama::Error),
    #[error(transparent)]
    Store(#[from] rain_store::StoreError),
    #[error("password hashing failed: {0}")]
    Hash(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing::error!(error = %self, "request failed");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html("<h1>Something went wrong</h1><p>RAIN hit an error. It has been logged.</p>"),
        )
            .into_response()
    }
}
