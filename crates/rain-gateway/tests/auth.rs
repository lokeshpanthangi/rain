//! Sign-in, sessions and CSRF (plan task W2).

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{PASSWORD, TestApp, csrf_in};

#[tokio::test]
async fn app_pages_send_a_signed_out_visitor_to_sign_in_and_back() {
    let app = TestApp::new().await;
    for path in ["/chat", "/memory", "/routines", "/settings"] {
        let reply = app.get(path, None).await;
        assert_eq!(reply.status, StatusCode::SEE_OTHER, "{path}");
        let next: String = form_urlencoded::byte_serialize(path.as_bytes()).collect();
        assert_eq!(
            reply.location(),
            Some(format!("/login?next={next}").as_str())
        );
    }
}

#[tokio::test]
async fn htmx_requests_are_told_to_load_the_sign_in_page() {
    let app = TestApp::new().await;
    let reply = app
        .send(
            Request::get("/chat")
                .header("hx-request", "true")
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.header("hx-redirect"), Some("/login"));
}

#[tokio::test]
async fn a_new_server_sends_sign_in_to_setup_and_setup_closes_once_used() {
    let app = TestApp::new().await;
    assert_eq!(app.get("/login", None).await.location(), Some("/setup"));
    let setup = app.get("/setup", None).await;
    assert_eq!(setup.status, StatusCode::OK);
    assert!(setup.body.contains("Setup code"));

    app.set_up_owner().await;

    assert_eq!(app.get("/setup", None).await.location(), Some("/login"));
    let again = app.set_up_owner().await;
    assert_eq!(again.location(), Some("/login"), "setup only works once");
    assert_eq!(
        rain_store::users::count_users(&app.state.db)
            .await
            .expect("count"),
        1
    );
}

#[tokio::test]
async fn setup_needs_the_code_from_the_server_log() {
    let app = TestApp::new().await;
    let reply = app
        .post_form(
            "/setup",
            None,
            &[
                ("setup_code", "AAAA-BBBB-CCCC-DDDD"),
                ("display_name", "Intruder"),
                ("username", "intruder"),
                ("password", PASSWORD),
                ("password_again", PASSWORD),
            ],
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert!(reply.body.contains("setup code doesn"));
    assert!(reply.cookie().is_none());
    assert_eq!(
        rain_store::users::count_users(&app.state.db)
            .await
            .expect("count"),
        0
    );
}

#[tokio::test]
async fn setup_explains_a_weak_or_mistyped_password() {
    let app = TestApp::new().await;
    let code = app.state.auth.setup_code().to_owned();
    for (password, again, says) in [
        ("short", "short", "at least 12 characters"),
        (PASSWORD, "something else entirely", "The two passwords don"),
    ] {
        let reply = app
            .post_form(
                "/setup",
                None,
                &[
                    ("setup_code", &code),
                    ("display_name", "Owner"),
                    ("username", "owner"),
                    ("password", password),
                    ("password_again", again),
                ],
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(reply.body.contains(says), "expected {says:?}");
        // What they typed (but never the password) is kept.
        assert!(reply.body.contains("value=\"owner\""));
        assert!(!reply.body.contains(password));
    }
}

#[tokio::test]
async fn setup_signs_the_owner_in_with_a_locked_down_cookie() {
    let app = TestApp::new().await;
    let reply = app.set_up_owner().await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location(), Some("/chat"));

    let set_cookie = reply.header("set-cookie").expect("cookie");
    assert!(set_cookie.starts_with("__Host-rain_session="));
    for part in ["Path=/", "HttpOnly", "SameSite=Lax", "Secure"] {
        assert!(set_cookie.contains(part), "cookie lacks {part}");
    }

    let cookie = reply.cookie().expect("cookie");
    let chat = app.get("/chat", Some(&cookie)).await;
    assert_eq!(chat.status, StatusCode::OK);
    assert!(chat.body.contains("Sign out"));
    assert!(csrf_in(&chat.body).is_some_and(|t| t.len() == 64));
    assert!(chat.body.contains("hx-headers='{\"X-CSRF-Token\": \""));
}

#[tokio::test]
async fn sign_in_works_with_the_right_password_only() {
    let app = TestApp::new().await;
    app.set_up_owner().await;

    let wrong = app
        .post_form(
            "/login",
            None,
            &[
                ("username", "owner"),
                ("password", "not the password at all"),
            ],
        )
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert!(wrong.body.contains("That username and password don"));
    assert!(wrong.cookie().is_none());

    let unknown = app
        .post_form(
            "/login",
            None,
            &[("username", "nobody"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(unknown.status, StatusCode::UNAUTHORIZED);

    let right = app
        .post_form(
            "/login",
            None,
            &[
                ("username", "OWNER"),
                ("password", PASSWORD),
                ("next", "/memory"),
            ],
        )
        .await;
    assert_eq!(right.status, StatusCode::SEE_OTHER);
    assert_eq!(right.location(), Some("/memory"));
    let cookie = right.cookie().expect("cookie");
    assert_eq!(
        app.get("/memory", Some(&cookie)).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn sign_in_never_sends_people_to_another_site() {
    let app = TestApp::new().await;
    app.set_up_owner().await;
    let page = app.get("/login?next=//evil.example", None).await;
    assert!(page.body.contains("name=\"next\" value=\"/chat\""));

    let reply = app
        .post_form(
            "/login",
            None,
            &[
                ("username", "owner"),
                ("password", PASSWORD),
                ("next", "https://evil.example"),
            ],
        )
        .await;
    assert_eq!(reply.location(), Some("/chat"));
}

#[tokio::test]
async fn the_sign_in_page_keeps_where_you_were_going() {
    let app = TestApp::new().await;
    app.set_up_owner().await;
    let page = app.get("/login?next=%2Froutines", None).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("name=\"next\" value=\"/routines\""));
}

#[tokio::test]
async fn too_many_wrong_passwords_pause_sign_in() {
    let app = TestApp::new().await;
    app.set_up_owner().await;
    for _ in 0..10 {
        let reply = app
            .post_form(
                "/login",
                None,
                &[("username", "owner"), ("password", "wrong guess")],
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let paused = app
        .post_form(
            "/login",
            None,
            &[("username", "owner"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(paused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(paused.body.contains("Too many tries"));
    assert!(paused.cookie().is_none(), "even the right password waits");
}

#[tokio::test]
async fn a_change_without_the_csrf_token_is_refused() {
    let (app, cookie, _csrf) = TestApp::signed_in().await;
    let reply = app.post_form("/logout", Some(&cookie), &[]).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let wrong = app
        .post_form(
            "/logout",
            Some(&cookie),
            &[("csrf", "0".repeat(64).as_str())],
        )
        .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    // Still signed in.
    assert_eq!(app.get("/chat", Some(&cookie)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn sign_out_with_the_form_token_ends_the_session() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let reply = app
        .post_form("/logout", Some(&cookie), &[("csrf", &csrf)])
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(reply.location(), Some("/"));
    assert!(
        reply
            .header("set-cookie")
            .is_some_and(|c| c.contains("Max-Age=0"))
    );
    assert_eq!(
        app.get("/chat", Some(&cookie)).await.status,
        StatusCode::SEE_OTHER,
        "the old cookie no longer works"
    );
}

#[tokio::test]
async fn htmx_can_send_the_token_as_a_header() {
    let (app, cookie, csrf) = TestApp::signed_in().await;
    let reply = app
        .send(
            Request::post("/logout")
                .header(header::HOST, "rain.test")
                .header(header::COOKIE, &cookie)
                .header("x-csrf-token", &csrf)
                .body(Body::empty())
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn a_post_from_another_site_is_refused() {
    let app = TestApp::new().await;
    app.set_up_owner().await;
    let reply = app
        .send(
            Request::post("/login")
                .header(header::HOST, "rain.test")
                .header(header::ORIGIN, "https://evil.example")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!("username=owner&password={PASSWORD}")))
                .expect("request"),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert!(reply.cookie().is_none());
}

#[tokio::test]
async fn signed_in_visitors_skip_the_sign_in_page() {
    let (app, cookie, _) = TestApp::signed_in().await;
    let reply = app.get("/login?next=/settings", Some(&cookie)).await;
    assert_eq!(reply.location(), Some("/settings"));
}

#[tokio::test]
async fn the_database_keeps_only_a_hash_of_the_session_token() {
    let (app, cookie, _) = TestApp::signed_in().await;
    let token = cookie.split_once('=').expect("name=value").1;
    let (stored,): (String,) = sqlx::query_as("SELECT token_hash FROM sessions")
        .fetch_one(&app.state.db)
        .await
        .expect("one session");
    assert_ne!(stored, token);
    assert_eq!(stored, rain_gateway::auth::token_hash(token));
}
