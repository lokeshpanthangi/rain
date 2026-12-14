//! Static files compiled into the binary, so a deploy is one file.
//!
//! Our own CSS and JS change with each release, so browsers keep them for an
//! hour. Vendored files (fonts, Three.js, htmx) carry their version in the path and
//! never change, so browsers may keep them for a year. Large vendored scripts
//! are also stored gzipped and sent that way when the browser accepts it.

use axum::{
    Router,
    extract::Path,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

use crate::AppState;

const SHORT_CACHE: &str = "public, max-age=3600";
const LONG_CACHE: &str = "public, max-age=31536000, immutable";

const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const WOFF2: &str = "font/woff2";
const SVG: &str = "image/svg+xml";

struct Asset {
    path: &'static str,
    content_type: &'static str,
    cache: &'static str,
    body: &'static [u8],
    gzipped: Option<&'static [u8]>,
}

macro_rules! asset {
    ($path:literal, $ct:expr, $cache:expr) => {
        Asset {
            path: $path,
            content_type: $ct,
            cache: $cache,
            body: include_bytes!(concat!("../../static/", $path)),
            gzipped: None,
        }
    };
    ($path:literal, $ct:expr, $cache:expr, gz) => {
        Asset {
            path: $path,
            content_type: $ct,
            cache: $cache,
            body: include_bytes!(concat!("../../static/", $path)),
            gzipped: Some(include_bytes!(concat!("../../static/", $path, ".gz"))),
        }
    };
}

static ASSETS: &[Asset] = &[
    asset!("app.css", CSS, SHORT_CACHE),
    asset!("app.js", JS, SHORT_CACHE),
    asset!("chat.js", JS, SHORT_CACHE),
    asset!("water.js", JS, SHORT_CACHE),
    asset!("favicon.svg", SVG, SHORT_CACHE),
    asset!("fonts/atkinson-hyperlegible-next.woff2", WOFF2, LONG_CACHE),
    asset!("vendor/three-0.187.0/three.module.js", JS, LONG_CACHE, gz),
    asset!("vendor/three-0.187.0/three.core.js", JS, LONG_CACHE, gz),
    asset!("vendor/htmx-2.0.11/htmx.min.js", JS, LONG_CACHE, gz),
];

pub fn router() -> Router<AppState> {
    Router::new().route("/static/{*path}", get(serve))
}

async fn serve(Path(path): Path<String>, headers: HeaderMap) -> Response {
    let Some(asset) = ASSETS.iter().find(|a| a.path == path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let accepts_gzip = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|e| e.trim().starts_with("gzip")));

    let mut response = match asset.gzipped {
        Some(gz) if accepts_gzip => {
            let mut r = gz.into_response();
            r.headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            r
        }
        _ => asset.body.into_response(),
    };
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(asset.content_type),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(asset.cache));
    if asset.gzipped.is_some() {
        h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    response
}
