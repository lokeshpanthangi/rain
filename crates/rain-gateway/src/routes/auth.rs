//! Sign-in pages: first-run setup, sign in and sign out.

use askama::Template;
use axum::{
    Form, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use rain_store::{auth as store, users::count_users};
use serde::Deserialize;

use crate::{
    AppError, AppState,
    auth::{
        MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS, clear_cookie, constant_time_eq, hash_password,
        load_session, normalise_setup_code, safe_next, session_token, spend_verify_time,
        start_session, token_hash, verify_password,
    },
    limiter::ClientIp,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_page).post(login_submit))
        .route("/setup", get(setup_page).post(setup_submit))
        .route("/logout", post(logout))
}

// ---------- Sign in ----------

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage<'a> {
    version: &'static str,
    next: &'a str,
    username: &'a str,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NextQuery {
    #[serde(default)]
    next: String,
}

async fn login_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<NextQuery>,
) -> Result<Response, AppError> {
    if count_users(&state.db).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    if load_session(&headers, &state).await?.is_some() {
        return Ok(Redirect::to(safe_next(&query.next)).into_response());
    }
    let page = LoginPage {
        version: state.version,
        next: safe_next(&query.next),
        username: "",
        error: None,
    };
    Ok(Html(page.render()?).into_response())
}

#[derive(Debug, Deserialize)]
struct LoginForm {
    username: String,
    password: String,
    #[serde(default)]
    next: String,
}

async fn login_submit(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Form(form): Form<LoginForm>,
) -> Result<Response, AppError> {
    let username = form.username.trim();
    let next = safe_next(&form.next);
    let again = |status: StatusCode, error: String| -> Result<Response, AppError> {
        let page = LoginPage {
            version: state.version,
            next,
            username,
            error: Some(error),
        };
        Ok((status, Html(page.render()?)).into_response())
    };

    if let Err(wait) = state.auth.limiter.check(ip) {
        let minutes = wait.as_secs().div_ceil(60).max(1);
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        return again(
            StatusCode::TOO_MANY_REQUESTS,
            format!("Too many tries from this device. Wait {minutes} {unit}, then try again."),
        );
    }

    let user_id = if form.password.len() > MAX_PASSWORD_BYTES {
        None
    } else {
        match store::find_login(&state.db, username).await? {
            Some(login) if verify_password(&form.password, &login.password_hash).await => {
                Some(login.user_id)
            }
            Some(_) => None,
            None => {
                spend_verify_time(&form.password).await;
                None
            }
        }
    };
    let Some(user_id) = user_id else {
        state.auth.limiter.record_failure(ip);
        return again(
            StatusCode::UNAUTHORIZED,
            "That username and password don't match.".to_owned(),
        );
    };

    state.auth.limiter.clear(ip);
    let cookie = start_session(&state, user_id).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(next)).into_response())
}

// ---------- First-run setup ----------

#[derive(Template)]
#[template(path = "setup.html")]
struct SetupPage<'a> {
    version: &'static str,
    display_name: &'a str,
    username: &'a str,
    min_password: usize,
    error: Option<&'static str>,
}

async fn setup_page(State(state): State<AppState>) -> Result<Response, AppError> {
    if count_users(&state.db).await? > 0 {
        return Ok(Redirect::to("/login").into_response());
    }
    let page = SetupPage {
        version: state.version,
        display_name: "",
        username: "",
        min_password: MIN_PASSWORD_CHARS,
        error: None,
    };
    Ok(Html(page.render()?).into_response())
}

#[derive(Debug, Deserialize)]
struct SetupForm {
    setup_code: String,
    display_name: String,
    username: String,
    password: String,
    password_again: String,
}

/// What is wrong with a setup form, in words for the person filling it in.
fn setup_problem(form: &SetupForm) -> Option<&'static str> {
    let name = form.display_name.trim();
    let username = form.username.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Some("Enter a name of up to 60 characters.");
    }
    let username_ok = (3..=32).contains(&username.chars().count())
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !username_ok {
        return Some("Choose a username of 3 to 32 letters, digits, dots, dashes or underscores.");
    }
    if form.password.chars().count() < MIN_PASSWORD_CHARS {
        return Some("Use a password of at least 12 characters.");
    }
    if form.password.len() > MAX_PASSWORD_BYTES {
        return Some("That password is too long. Use one under 1,000 characters.");
    }
    if form.password != form.password_again {
        return Some("The two passwords don't match.");
    }
    None
}

async fn setup_submit(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Form(form): Form<SetupForm>,
) -> Result<Response, AppError> {
    if count_users(&state.db).await? > 0 {
        return Ok(Redirect::to("/login").into_response());
    }
    let again = |status: StatusCode, error: &'static str| -> Result<Response, AppError> {
        let page = SetupPage {
            version: state.version,
            display_name: form.display_name.trim(),
            username: form.username.trim(),
            min_password: MIN_PASSWORD_CHARS,
            error: Some(error),
        };
        Ok((status, Html(page.render()?)).into_response())
    };

    if state.auth.limiter.check(ip).is_err() {
        return again(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many tries from this device. Wait a few minutes, then try again.",
        );
    }
    let code_ok = constant_time_eq(
        normalise_setup_code(&form.setup_code).as_bytes(),
        normalise_setup_code(state.auth.setup_code()).as_bytes(),
    );
    if !code_ok {
        state.auth.limiter.record_failure(ip);
        return again(
            StatusCode::UNAUTHORIZED,
            "That setup code doesn't match. Copy it again from the server's log.",
        );
    }
    if let Some(problem) = setup_problem(&form) {
        return again(StatusCode::UNPROCESSABLE_ENTITY, problem);
    }

    let password_hash = hash_password(&form.password).await?;
    let owner = store::create_first_owner(
        &state.db,
        store::NewAccount {
            display_name: form.display_name.trim(),
            username: form.username.trim(),
            password_hash: &password_hash,
        },
    )
    .await?;
    let Some(owner) = owner else {
        // Someone finished setup a moment earlier.
        return Ok(Redirect::to("/login").into_response());
    };
    tracing::info!(user = %owner.id, "owner account created");
    state.auth.limiter.clear(ip);
    let cookie = start_session(&state, owner.id).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to("/chat")).into_response())
}

// ---------- Sign out ----------

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, AppError> {
    if let Some(token) = session_token(&headers, &state) {
        store::delete_session(&state.db, &token_hash(&token)).await?;
    }
    Ok((
        [(header::SET_COOKIE, clear_cookie(&state))],
        Redirect::to("/"),
    )
        .into_response())
}
