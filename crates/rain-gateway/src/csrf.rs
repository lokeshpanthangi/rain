//! Cross-site request forgery protection, applied to every route.
//!
//! A request that changes something (anything but GET, HEAD and OPTIONS):
//! 1. must come from this site: a browser's `Origin` header has to name this
//!    host, and `Sec-Fetch-Site` may not say `cross-site`;
//! 2. when it carries a live session, must also carry that session's CSRF
//!    token, either in an `X-CSRF-Token` header (htmx sends it from
//!    `hx-headers` on `<body>`) or in a `csrf` form field.
//!
//! Requests without a session (signing in, first-run setup) only need step 1.

use axum::{
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{
    AppState,
    auth::{LoadedSession, constant_time_eq, load_session},
};

/// The header htmx sends the token in.
pub const CSRF_HEADER: &str = "x-csrf-token";
/// The hidden form field name.
pub const CSRF_FIELD: &str = "csrf";
/// Forms bigger than this are refused before they are read.
const MAX_FORM_BYTES: usize = 256 * 1024;

pub async fn protect(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if safe {
        return next.run(request).await;
    }

    if !same_origin(request.headers()) {
        return refuse("This request came from another site.");
    }

    let record = match load_session(request.headers(), &state).await {
        Ok(record) => record,
        Err(error) => return error.into_response(),
    };
    let Some(session) = record.clone() else {
        let mut request = request;
        request.extensions_mut().insert(LoadedSession(None));
        return next.run(request).await;
    };

    let (supplied, mut request) = match supplied_token(request).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let matches = supplied
        .as_deref()
        .is_some_and(|t| constant_time_eq(t.as_bytes(), session.csrf_token.as_bytes()));
    if !matches {
        return refuse("This form has expired. Go back, reload the page and try again.");
    }
    request.extensions_mut().insert(LoadedSession(record));
    next.run(request).await
}

fn refuse(message: &'static str) -> Response {
    (StatusCode::FORBIDDEN, message).into_response()
}

/// Whether a browser says the request started on this site.
fn same_origin(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if let Some(origin) = headers.get(header::ORIGIN) {
        let Ok(origin) = origin.to_str() else {
            return false;
        };
        let Some(host) = host else {
            return false;
        };
        let origin_host = origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"));
        return origin_host.is_some_and(|o| o.eq_ignore_ascii_case(host));
    }
    // No Origin: an older browser or a non-browser client. Modern browsers
    // still say where a request came from in Sec-Fetch-Site.
    headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .is_none_or(|site| site != "cross-site")
}

/// The CSRF token from the header, or else from the form body. Reading the
/// body consumes it, so the request is rebuilt with the same bytes.
async fn supplied_token(request: Request) -> Result<(Option<String>, Request), Response> {
    if let Some(token) = request
        .headers()
        .get(CSRF_HEADER)
        .and_then(|v| v.to_str().ok())
    {
        let token = token.to_owned();
        return Ok((Some(token), request));
    }

    let is_form = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with("application/x-www-form-urlencoded"));
    if !is_form {
        return Ok((None, request));
    }

    let (parts, body) = request.into_parts();
    let bytes = to_bytes(body, MAX_FORM_BYTES)
        .await
        .map_err(|_| (StatusCode::PAYLOAD_TOO_LARGE, "This form is too large.").into_response())?;
    let token = form_urlencoded::parse(&bytes)
        .find(|(key, _)| key == CSRF_FIELD)
        .map(|(_, value)| value.into_owned());
    Ok((token, Request::from_parts(parts, Body::from(bytes))))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(*k, HeaderValue::from_static(v));
        }
        map
    }

    #[test]
    fn origin_must_name_this_host() {
        assert!(same_origin(&headers(&[
            ("host", "rain.example"),
            ("origin", "https://rain.example")
        ])));
        assert!(same_origin(&headers(&[
            ("host", "127.0.0.1:3000"),
            ("origin", "http://127.0.0.1:3000")
        ])));
        assert!(!same_origin(&headers(&[
            ("host", "rain.example"),
            ("origin", "https://evil.example")
        ])));
        assert!(!same_origin(&headers(&[
            ("host", "rain.example"),
            ("origin", "null")
        ])));
    }

    #[test]
    fn without_origin_a_cross_site_fetch_is_refused() {
        assert!(same_origin(&headers(&[("host", "rain.example")])));
        assert!(same_origin(&headers(&[("sec-fetch-site", "same-origin")])));
        assert!(!same_origin(&headers(&[("sec-fetch-site", "cross-site")])));
    }
}
