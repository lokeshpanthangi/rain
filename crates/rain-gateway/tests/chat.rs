//! The chat screen with echo replies (plan task W3).

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{TestApp, csrf_in};

/// Post a message with htmx's headers, the way the page does with JS on.
async fn htmx_send(
    app: &TestApp,
    cookie: &str,
    csrf: &str,
    path: &str,
    text: &str,
) -> common::Reply {
    let body: String = form_urlencoded::Serializer::new(String::new())
        .append_pair("message", text)
        .finish();
    app.send(
        Request::post(path)
            .header(header::HOST, "rain.test")
            .header(header::COOKIE, cookie)
            .header("hx-request", "true")
            .header("x-csrf-token", csrf)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .expect("request"),
    )
    .await
}

/// Start a chat with a plain form post and return its path.
async fn start_chat(app: &TestApp, cookie: &str, csrf: &str, text: &str) -> String {
    let reply = app
        .post_form("/chat", Some(cookie), &[("csrf", csrf), ("message", text)])
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.body);
    let location = reply.location().expect("redirect").to_owned();
    location
        .strip_suffix("#latest")
        .expect("lands on the latest message")
        .to_owned()
}

#[tokio::test]
async fn a_new_user_sees_an_empty_chat_with_a_working_composer() {
    let (app, cookie, _) = TestApp::signed_in().await;
    let page = app.get("/chat", Some(&cookie)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body
            .contains("Your conversations will be listed here.")
    );
    assert!(page.body.contains("action=\"/chat\""));
    assert!(page.body.contains("name=\"message\""));
    assert!(!page.body.contains("disabled"), "the composer is live");
    assert!(page.body.contains("/static/vendor/htmx-2.0.11/htmx.min.js"));
}

#[tokio::test]
async fn starting_a_chat_stores_the_message_and_an_echo() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let path = start_chat(&app, &cookie, &csrf, "Plan a quiet Sunday").await;
    assert!(path.starts_with("/chat/"));

    let page = app.get(&path, Some(&cookie)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains(">Plan a quiet Sunday</h1>"),
        "titled from the message"
    );
    assert!(page.body.contains("class=\"msg msg-user\""));
    assert!(page.body.contains("class=\"msg msg-reply\""));
    assert!(page.body.contains("You said: Plan a quiet Sunday"));
    // It is listed, and marked as the open one.
    assert!(
        page.body
            .contains(&format!("href=\"{path}\" aria-current=\"page\""))
    );
    assert!(csrf_in(&page.body).is_some());
}

#[tokio::test]
async fn sending_without_javascript_redirects_back_to_the_chat() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let path = start_chat(&app, &cookie, &csrf, "First").await;
    let reply = app
        .post_form(
            &format!("{path}/messages"),
            Some(&cookie),
            &[("csrf", &csrf), ("message", "Second")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location(), Some(format!("{path}#latest").as_str()));

    let page = app.get(&path, Some(&cookie)).await.body;
    let first = page.find("You said: First").expect("first echo");
    let second = page.find(">Second</div>").expect("second message");
    assert!(first < second, "messages are oldest first");
}

#[tokio::test]
async fn sending_with_htmx_returns_just_the_new_messages() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let path = start_chat(&app, &cookie, &csrf, "First").await;
    let reply = htmx_send(
        &app,
        &cookie,
        &csrf,
        &format!("{path}/messages"),
        "Line one\nLine <two>",
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(!reply.body.contains("<html"), "a fragment, not a page");
    assert_eq!(reply.body.matches("<li class=\"msg").count(), 2);
    assert!(
        reply.body.contains("Line one\nLine &#60;two&#62;")
            || reply.body.contains("Line one\nLine &lt;two&gt;"),
        "text is escaped and keeps its line break: {}",
        reply.body
    );
    assert!(!reply.body.contains("<two>"));
}

#[tokio::test]
async fn an_empty_message_is_refused_with_a_reason() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let blank = app
        .post_form(
            "/chat",
            Some(&cookie),
            &[("csrf", &csrf), ("message", "   ")],
        )
        .await;
    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(blank.body.contains("Write a message first."));

    let path = start_chat(&app, &cookie, &csrf, "Hello").await;
    let reply = htmx_send(&app, &cookie, &csrf, &format!("{path}/messages"), "").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body, "Write a message first.");
}

#[tokio::test]
async fn sending_needs_the_csrf_token() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let path = start_chat(&app, &cookie, &csrf, "Hello").await;
    let reply = app
        .post_form(
            &format!("{path}/messages"),
            Some(&cookie),
            &[("message", "sneaky")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let page = app.get(&path, Some(&cookie)).await.body;
    assert!(!page.contains("sneaky"));
}

#[tokio::test]
async fn unknown_or_malformed_chat_ids_are_not_found() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    for path in ["/chat/not-an-id", "/chat/01KCDN5Z8W6V2ZJ6QK8B7Y3T4M"] {
        assert_eq!(
            app.get(path, Some(&cookie)).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let reply = app
        .post_form(
            "/chat/01KCDN5Z8W6V2ZJ6QK8B7Y3T4M/messages",
            Some(&cookie),
            &[("csrf", &csrf), ("message", "hello")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn one_users_chat_is_not_found_for_another() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let path = start_chat(&app, &cookie, &csrf, "Private note").await;

    // A second account on the same server, made the way the admin CLI will.
    let hash = rain_gateway::auth::hash_password(common::PASSWORD)
        .await
        .expect("hash");
    rain_store::auth::create_account(
        &app.state.db,
        rain_store::auth::NewAccount {
            display_name: "Guest",
            username: "guest",
            password_hash: &hash,
        },
    )
    .await
    .expect("second account");
    let guest = app
        .post_form(
            "/login",
            None,
            &[("username", "guest"), ("password", common::PASSWORD)],
        )
        .await
        .cookie()
        .expect("guest cookie");
    let guest_csrf = csrf_in(&app.get("/chat", Some(&guest)).await.body).expect("csrf");

    assert_eq!(
        app.get(&path, Some(&guest)).await.status,
        StatusCode::NOT_FOUND
    );
    let list = app.get("/chat", Some(&guest)).await.body;
    assert!(!list.contains("Private note"));
    let reply = app
        .post_form(
            &format!("{path}/messages"),
            Some(&guest),
            &[("csrf", &guest_csrf), ("message", "hi")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_list_shows_the_most_recent_chat_first() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let older = start_chat(&app, &cookie, &csrf, "Older chat").await;
    start_chat(&app, &cookie, &csrf, "Newer chat").await;
    // Writing in the older chat moves it back to the top.
    app.post_form(
        &format!("{older}/messages"),
        Some(&cookie),
        &[("csrf", &csrf), ("message", "bump")],
    )
    .await;

    let page = app.get("/chat", Some(&cookie)).await.body;
    let older_at = page.find(">Older chat<").expect("older listed");
    let newer_at = page.find(">Newer chat<").expect("newer listed");
    assert!(older_at < newer_at);
}

#[tokio::test]
async fn htmx_and_the_chat_script_are_served() {
    let app = TestApp::new().await;
    let htmx = app
        .get("/static/vendor/htmx-2.0.11/htmx.min.js", None)
        .await;
    assert_eq!(htmx.status, StatusCode::OK);
    assert!(htmx.body.starts_with("var htmx="));
    assert!(
        htmx.header("cache-control")
            .is_some_and(|c| c.contains("immutable"))
    );
    let script = app.get("/static/chat.js", None).await;
    assert_eq!(script.status, StatusCode::OK);
    assert!(script.body.contains("htmx:afterRequest"));
}
