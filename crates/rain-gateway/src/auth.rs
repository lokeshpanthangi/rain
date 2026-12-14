//! Sign-in: password hashing, session tokens, the session cookie and the
//! `CurrentUser` extractor.
//!
//! How a session works:
//! - Signing in makes a random 32-byte token. The browser gets the token in
//!   an `HttpOnly; SameSite=Lax` cookie (also `Secure` with the `__Host-`
//!   prefix unless turned off in config). The database keeps only its SHA-256.
//! - Each session also has its own CSRF token, put in every form as a hidden
//!   `csrf` field and on `<body>` as an `hx-headers` value for htmx. The
//!   `csrf` middleware checks it on every request that changes something.
//! - A session ends after `rain_store::auth::SESSION_IDLE_DAYS` without use.

use std::{fmt::Write as _, sync::OnceLock};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
};
use rain_store::auth::SessionRecord;
use rain_types::{User, UserId};
use sha2::{Digest, Sha256};

use crate::{AppError, AppState};

/// Cookie name when the cookie is `Secure`. The `__Host-` prefix makes the
/// browser refuse it unless it is `Secure`, has `Path=/` and no `Domain`.
const SECURE_COOKIE: &str = "__Host-rain_session";
/// Cookie name over plain HTTP (only when `secure_cookies` is off).
const PLAIN_COOKIE: &str = "rain_session";
/// Browsers cap cookie lifetimes at 400 days. The server ends idle sessions
/// sooner, so this only means "keep it until the server says otherwise".
const COOKIE_MAX_AGE_SECS: u64 = 400 * 24 * 60 * 60;

/// Passwords shorter than this are refused.
pub const MIN_PASSWORD_CHARS: usize = 12;
/// Longer than this is not a password, and hashing it would waste time.
pub const MAX_PASSWORD_BYTES: usize = 1024;

// ---------- Passwords ----------

/// Hash a password with Argon2id. Runs on a blocking thread, because it is
/// deliberately slow.
pub async fn hash_password(password: &str) -> Result<String, AppError> {
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(|e| AppError::Hash(e.to_string()))
    })
    .await
    .map_err(|e| AppError::Hash(e.to_string()))?
}

/// Check a password against a stored hash. Any problem counts as a mismatch.
pub async fn verify_password(password: &str, stored_hash: &str) -> bool {
    let password = password.to_owned();
    let stored_hash = stored_hash.to_owned();
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&stored_hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await
    .unwrap_or(false)
}

/// Check a password against a throwaway hash, so a sign-in with an unknown
/// username takes as long as one with a wrong password.
pub async fn spend_verify_time(password: &str) {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let dummy = match DUMMY.get() {
        Some(hash) => hash.clone(),
        None => match hash_password(&random_token()).await {
            Ok(hash) => DUMMY.get_or_init(|| hash).clone(),
            Err(_) => return,
        },
    };
    let _ = verify_password(password, &dummy).await;
}

// ---------- Tokens ----------

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    // The operating system's random source failing is not something the
    // server can carry on from: every token would be guessable.
    #[allow(clippy::expect_used)]
    getrandom::fill(&mut bytes).expect("the OS random number generator failed");
    bytes
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// 32 random bytes as 64 hex characters.
pub fn random_token() -> String {
    to_hex(&random_bytes::<32>())
}

/// The SHA-256 of a session token, as stored in the database.
pub fn token_hash(token: &str) -> String {
    to_hex(&Sha256::digest(token.as_bytes()))
}

/// Compare two secrets in time that does not depend on where they differ.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A one-time code for the first-run setup page: 80 random bits as 16
/// Crockford base32 characters, shown in groups of four.
pub fn new_setup_code() -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let bytes = random_bytes::<10>();
    let mut bits: u128 = 0;
    for b in bytes {
        bits = (bits << 8) | u128::from(b);
    }
    let mut out = String::with_capacity(19);
    for i in 0..16 {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        let index = ((bits >> (75 - 5 * i)) & 0x1f) as usize;
        out.push(char::from(ALPHABET[index]));
    }
    out
}

/// A setup code as typed, reduced to its 16 characters for comparing.
pub fn normalise_setup_code(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

// ---------- The cookie ----------

fn cookie_name(state: &AppState) -> &'static str {
    if state.auth.settings.secure_cookies {
        SECURE_COOKIE
    } else {
        PLAIN_COOKIE
    }
}

/// The session token from the request's cookies, if any.
pub fn session_token(headers: &HeaderMap, state: &AppState) -> Option<String> {
    let name = cookie_name(state);
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
        .filter(|value| !value.is_empty())
}

fn cookie_header(state: &AppState, value: &str, max_age: u64) -> HeaderValue {
    let secure = if state.auth.settings.secure_cookies {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}",
        cookie_name(state)
    );
    // Built only from a fixed name and hex characters, so always valid.
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Sign a user in: store a new session and return the `Set-Cookie` value.
pub async fn start_session(state: &AppState, user_id: UserId) -> Result<HeaderValue, AppError> {
    let token = random_token();
    rain_store::auth::create_session(&state.db, &token_hash(&token), user_id, &random_token())
        .await?;
    Ok(cookie_header(state, &token, COOKIE_MAX_AGE_SECS))
}

/// A `Set-Cookie` value that removes the session cookie.
pub fn clear_cookie(state: &AppState) -> HeaderValue {
    cookie_header(state, "", 0)
}

/// Look up the live session for a request, once per request: the CSRF
/// middleware stores what it found in the request's extensions and the
/// extractor reuses it.
pub async fn load_session(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<SessionRecord>, AppError> {
    match session_token(headers, state) {
        Some(token) => Ok(rain_store::auth::find_session(&state.db, &token_hash(&token)).await?),
        None => Ok(None),
    }
}

/// What the CSRF middleware found, kept for the extractor.
#[derive(Debug, Clone)]
pub struct LoadedSession(pub Option<SessionRecord>);

// ---------- The extractor ----------

/// The signed-in user. A handler that takes this only runs for a signed-in
/// browser; everyone else is sent to `/login` (and back afterwards).
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub user: User,
    /// Goes in every form (`csrf` field) and in `hx-headers`.
    pub csrf_token: String,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let record = match parts.extensions.get::<LoadedSession>() {
            Some(LoadedSession(record)) => record.clone(),
            None => load_session(&parts.headers, state)
                .await
                .map_err(IntoResponse::into_response)?,
        };
        match record {
            Some(record) => Ok(Self {
                user: record.user,
                csrf_token: record.csrf_token,
            }),
            None => Err(sign_in_first(parts)),
        }
    }
}

/// Where to send someone who isn't signed in.
fn sign_in_first(parts: &Parts) -> Response {
    // htmx would swap the sign-in page into part of the screen; tell it to
    // load the page properly instead.
    if parts.headers.contains_key("hx-request") {
        let mut response = StatusCode::UNAUTHORIZED.into_response();
        response
            .headers_mut()
            .insert("hx-redirect", HeaderValue::from_static("/login"));
        return response;
    }
    if parts.method == Method::GET {
        let path = parts
            .uri
            .path_and_query()
            .map_or("/", |pq| pq.as_str())
            .to_owned();
        let next: String = form_urlencoded::byte_serialize(path.as_bytes()).collect();
        return Redirect::to(&format!("/login?next={next}")).into_response();
    }
    Redirect::to("/login").into_response()
}

/// A place to go after signing in: a path on this site, never another host.
pub fn safe_next(next: &str) -> &str {
    let is_local_path = next.starts_with('/')
        && !next.starts_with("//")
        && !next.starts_with("/\\")
        && !next.chars().any(|c| c.is_control() || c == '\\');
    if is_local_path && next != "/login" && next != "/setup" {
        next
    } else {
        "/chat"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_password_verifies_only_against_its_own_hash() {
        let hash = hash_password("correct horse battery").await.expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("correct horse battery", &hash).await);
        assert!(!verify_password("correct horse battery!", &hash).await);
        assert!(!verify_password("anything", "not a hash").await);
    }

    #[test]
    fn tokens_are_random_hex_and_hash_to_hex() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        assert_eq!(token_hash(&a).len(), 64);
        assert_ne!(token_hash(&a), a);
    }

    #[test]
    fn constant_time_eq_compares_whole_values() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }

    #[test]
    fn setup_codes_survive_how_people_type_them() {
        let code = new_setup_code();
        assert_eq!(code.len(), 19);
        assert_eq!(code.matches('-').count(), 3);
        let typed = code.to_lowercase().replace('-', " ");
        assert_eq!(normalise_setup_code(&typed), normalise_setup_code(&code));
        assert_eq!(normalise_setup_code("o1lI"), "0111");
        assert_ne!(new_setup_code(), code);
    }

    #[test]
    fn next_only_goes_to_this_site() {
        assert_eq!(safe_next("/memory?tab=1"), "/memory?tab=1");
        for bad in [
            "",
            "https://evil.example",
            "//evil.example",
            "/\\evil.example",
            "/login",
            "javascript:alert(1)",
        ] {
            assert_eq!(safe_next(bad), "/chat", "{bad:?}");
        }
    }
}
