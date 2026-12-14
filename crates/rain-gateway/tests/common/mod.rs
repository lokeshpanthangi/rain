//! Helpers shared by the route tests: an app on an in-memory database, a
//! way to send requests, and a signed-in owner.

#![allow(dead_code)]

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rain_gateway::{AppState, router};
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery staple";

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    pub fn location(&self) -> Option<&str> {
        self.header("location")
    }

    /// `name=value` from the `Set-Cookie` header, ready to send back.
    pub fn cookie(&self) -> Option<String> {
        self.header("set-cookie")
            .and_then(|c| c.split(';').next())
            .map(str::to_owned)
    }
}

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
}

impl TestApp {
    pub async fn new() -> Self {
        let db = rain_store::connect_in_memory().await.expect("in-memory db");
        let state = AppState::new(db);
        Self {
            router: router(state.clone()),
            state,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    pub async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut request = Request::get(path).header(header::HOST, "rain.test");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        self.send(request.body(Body::empty()).expect("request"))
            .await
    }

    /// Post a form the way a same-site browser would.
    pub async fn post_form(
        &self,
        path: &str,
        cookie: Option<&str>,
        fields: &[(&str, &str)],
    ) -> Reply {
        let body: String = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let mut request = Request::post(path)
            .header(header::HOST, "rain.test")
            .header(header::ORIGIN, "https://rain.test")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        self.send(request.body(Body::from(body)).expect("request"))
            .await
    }

    /// Run first-run setup with a username of "owner".
    pub async fn set_up_owner(&self) -> Reply {
        let code = self.state.auth.setup_code().to_owned();
        self.post_form(
            "/setup",
            None,
            &[
                ("setup_code", &code),
                ("display_name", "Owner"),
                ("username", "owner"),
                ("password", PASSWORD),
                ("password_again", PASSWORD),
            ],
        )
        .await
    }

    /// A signed-in owner: the cookie and the session's CSRF token.
    pub async fn signed_in() -> (Self, String, String) {
        let app = Self::new().await;
        let reply = app.set_up_owner().await;
        assert_eq!(reply.status, StatusCode::SEE_OTHER, "setup: {}", reply.body);
        let cookie = reply.cookie().expect("session cookie");
        let page = app.get("/chat", Some(&cookie)).await;
        let csrf = csrf_in(&page.body).expect("csrf token on the page");
        (app, cookie, csrf)
    }
}

/// The CSRF token from a page's hidden `csrf` field.
pub fn csrf_in(html: &str) -> Option<String> {
    let start = html.find("name=\"csrf\" value=\"")? + "name=\"csrf\" value=\"".len();
    let len = html[start..].find('"')?;
    Some(html[start..start + len].to_owned())
}
