//! Remote MCP servers, reached straight from the phone.
//!
//! RAIN speaks MCP's Streamable HTTP transport: JSON-RPC requests POSTed to
//! the server's one address, answered with JSON or a short event stream.
//! Sign-in uses OAuth 2.1 with PKCE as MCP specifies: find the server's
//! sign-in service, register RAIN with it, open the sign-in page in the
//! phone's browser, and swap the code that comes back for tokens. Tokens
//! live in the phone's secure store (through the app), never in the
//! database.

use std::io::Read;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The protocol version RAIN asks for.
const PROTOCOL: &str = "2025-06-18";
/// Where the sign-in page sends the person back to. Each app registers it.
pub const REDIRECT_URI: &str = "in.saneai.rain:/oauth";
/// The most text one tool result keeps.
const MAX_RESULT_CHARS: usize = 20_000;
/// The most a server's answer can be.
const MAX_BODY: u64 = 4 * 1024 * 1024;
/// Tool descriptions are cut to this many characters, to keep prompts small.
const MAX_DESCRIPTION: usize = 1_000;

/// One tool a server offers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    /// The server says the tool only reads.
    pub read_only: bool,
}

impl McpTool {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
            "readOnly": self.read_only,
        })
    }

    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        let name = value["name"].as_str()?.to_owned();
        let description: String = value["description"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(MAX_DESCRIPTION)
            .collect();
        let mut input_schema = value
            .get("inputSchema")
            .filter(|s| s.is_object())
            .cloned()
            .unwrap_or_else(|| json!({ "type": "object" }));
        if input_schema.get("type").is_none() {
            input_schema["type"] = json!("object");
        }
        let read_only = value["readOnly"].as_bool().unwrap_or(false)
            || value["annotations"]["readOnlyHint"]
                .as_bool()
                .unwrap_or(false);
        Some(Self {
            name,
            description,
            input_schema,
            read_only,
        })
    }
}

/// Why a call to a server failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum McpError {
    /// The server wants the person to sign in. Carries the address of its
    /// sign-in details when the server named it.
    SignIn {
        resource_metadata: Option<String>,
    },
    Failed(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignIn { .. } => f.write_str("This connection needs you to sign in."),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

/// Tokens for one server, as kept in the secure store.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
    pub token_endpoint: Option<String>,
    pub client_id: Option<String>,
    pub resource: Option<String>,
}

impl Tokens {
    pub(crate) fn plain(access: String) -> Self {
        Self {
            access,
            ..Self::default()
        }
    }

    pub(crate) fn to_secret(&self) -> String {
        json!({
            "access_token": self.access,
            "refresh_token": self.refresh,
            "expires_at": self.expires_at,
            "token_endpoint": self.token_endpoint,
            "client_id": self.client_id,
            "resource": self.resource,
        })
        .to_string()
    }

    pub(crate) fn from_secret(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        Some(Self {
            access: s("access_token")?,
            refresh: s("refresh_token"),
            expires_at: v["expires_at"].as_i64(),
            token_endpoint: s("token_endpoint"),
            client_id: s("client_id"),
            resource: s("resource"),
        })
    }

    /// Whether the access token is about to run out and can be renewed.
    pub(crate) fn needs_refresh(&self, now: i64) -> bool {
        self.refresh.is_some()
            && self.token_endpoint.is_some()
            && self.expires_at.is_some_and(|at| at <= now + 60)
    }
}

/// One open conversation with a server.
#[derive(Debug)]
pub(crate) struct Client {
    agent: ureq::Agent,
    url: String,
    token: Option<String>,
    session: Option<String>,
    next_id: u64,
    ready: bool,
}

impl Client {
    pub(crate) fn new(agent: ureq::Agent, url: &str, token: Option<String>) -> Self {
        Self {
            agent,
            url: url.to_owned(),
            token,
            session: None,
            next_id: 1,
            ready: false,
        }
    }

    pub(crate) fn set_token(&mut self, token: Option<String>) {
        self.token = token;
        self.ready = false;
        self.session = None;
    }

    /// Open the session: `initialize`, then `notifications/initialized`.
    pub(crate) fn connect(&mut self) -> Result<(), McpError> {
        if self.ready {
            return Ok(());
        }
        self.session = None;
        let params = json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "RAIN", "version": env!("CARGO_PKG_VERSION") }
        });
        self.send("initialize", Some(params), true)?;
        self.send("notifications/initialized", None, false)?;
        self.ready = true;
        Ok(())
    }

    /// Every tool the server offers, following its pages.
    pub(crate) fn list_tools(&mut self) -> Result<Vec<McpTool>, McpError> {
        self.connect()?;
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..20 {
            let params = cursor.as_ref().map(|c| json!({ "cursor": c }));
            let result = self.request("tools/list", params)?;
            for tool in result["tools"].as_array().into_iter().flatten() {
                if let Some(tool) = McpTool::from_json(tool) {
                    tools.push(tool);
                }
            }
            cursor = result["nextCursor"].as_str().map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    /// Run one tool. Returns its text and whether the tool says it failed.
    pub(crate) fn call_tool(
        &mut self,
        name: &str,
        input: &Value,
    ) -> Result<(String, bool), McpError> {
        self.connect()?;
        let arguments = if input.is_object() {
            input.clone()
        } else {
            json!({})
        };
        let result = self.request(
            "tools/call",
            Some(json!({ "name": name, "arguments": arguments })),
        )?;
        Ok((
            result_text(&result),
            result["isError"].as_bool().unwrap_or(false),
        ))
    }

    /// A request, opening a new session once if the server forgot ours.
    fn request(&mut self, method: &str, params: Option<Value>) -> Result<Value, McpError> {
        match self.send(method, params.clone(), true) {
            Err(McpError::Failed(reason)) if reason == SESSION_GONE => {
                self.ready = false;
                self.connect()?;
                self.send(method, params, true)
            }
            other => other,
        }
    }

    fn send(
        &mut self,
        method: &str,
        params: Option<Value>,
        wants_answer: bool,
    ) -> Result<Value, McpError> {
        let mut message = json!({ "jsonrpc": "2.0", "method": method });
        if let Some(params) = params {
            message["params"] = params;
        }
        let id = self.next_id;
        if wants_answer {
            message["id"] = json!(id);
            self.next_id += 1;
        }
        let body = serde_json::to_vec(&message).map_err(|e| McpError::Failed(e.to_string()))?;
        let mut builder = self
            .agent
            .post(&self.url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream");
        if method != "initialize" {
            builder = builder.header("mcp-protocol-version", PROTOCOL);
        }
        if let Some(session) = &self.session {
            builder = builder.header("mcp-session-id", session);
        }
        if let Some(token) = &self.token {
            builder = builder.header("authorization", &format!("Bearer {token}"));
        }
        let response = builder
            .send(&body[..])
            .map_err(|e| McpError::Failed(format!("Couldn't reach the server: {e}")))?;
        let status = response.status().as_u16();
        if status == 401 {
            let resource_metadata = response
                .headers()
                .get("www-authenticate")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| auth_param(v, "resource_metadata"));
            return Err(McpError::SignIn { resource_metadata });
        }
        if status == 404 && self.session.is_some() {
            return Err(McpError::Failed(SESSION_GONE.into()));
        }
        if status == 403 {
            return Err(McpError::Failed(
                "The server refused: this account isn't allowed to do that.".into(),
            ));
        }
        if let Some(session) = response
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            self.session = Some(session.to_owned());
        }
        let is_stream = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/event-stream"));
        if !wants_answer {
            return if (200..300).contains(&status) {
                Ok(Value::Null)
            } else {
                Err(McpError::Failed(format!(
                    "The server answered with error {status}."
                )))
            };
        }
        let mut reader = response.into_body().into_reader().take(MAX_BODY);
        let answer = if is_stream {
            read_stream(&mut reader, id)?
        } else {
            let mut raw = Vec::new();
            reader
                .read_to_end(&mut raw)
                .map_err(|e| McpError::Failed(format!("The server stopped answering: {e}")))?;
            if !(200..300).contains(&status) && raw.is_empty() {
                return Err(McpError::Failed(format!(
                    "The server answered with error {status}."
                )));
            }
            serde_json::from_slice(&raw).map_err(|_| {
                McpError::Failed(format!(
                    "The server sent something unreadable (status {status})."
                ))
            })?
        };
        rpc_result(answer)
    }
}

const SESSION_GONE: &str = "The server ended the session.";

/// Read an event stream until the answer to request `id` arrives.
fn read_stream(reader: &mut dyn Read, id: u64) -> Result<Value, McpError> {
    let mut parser = rain_llm::sse::SseParser::new();
    let mut buf = [0u8; 8 * 1024];
    loop {
        let read = reader
            .read(&mut buf)
            .map_err(|e| McpError::Failed(format!("The server stopped answering: {e}")))?;
        if read == 0 {
            return Err(McpError::Failed(
                "The server closed the stream before answering.".into(),
            ));
        }
        for event in parser.push(&buf[..read]) {
            let Ok(message) = serde_json::from_str::<Value>(&event.data) else {
                continue;
            };
            if message.get("id").and_then(Value::as_u64) == Some(id)
                && (message.get("result").is_some() || message.get("error").is_some())
            {
                return Ok(message);
            }
        }
    }
}

fn rpc_result(answer: Value) -> Result<Value, McpError> {
    if let Some(error) = answer.get("error") {
        let message = error["message"]
            .as_str()
            .unwrap_or("The server reported an error.");
        return Err(McpError::Failed(message.chars().take(500).collect()));
    }
    Ok(answer.get("result").cloned().unwrap_or(Value::Null))
}

/// The text of a `tools/call` result: its text parts, and a note for each
/// part that isn't text.
pub(crate) fn result_text(result: &Value) -> String {
    let mut out = String::new();
    for part in result["content"].as_array().into_iter().flatten() {
        if !out.is_empty() {
            out.push('\n');
        }
        match part["type"].as_str() {
            Some("text") => out.push_str(part["text"].as_str().unwrap_or("")),
            Some("resource") => {
                let resource = &part["resource"];
                match resource["text"].as_str() {
                    Some(text) => out.push_str(text),
                    None => out.push_str(&format!(
                        "[A file: {}]",
                        resource["uri"].as_str().unwrap_or("unnamed")
                    )),
                }
            }
            Some("resource_link") => out.push_str(&format!(
                "[Link: {} {}]",
                part["name"].as_str().unwrap_or(""),
                part["uri"].as_str().unwrap_or("")
            )),
            Some(other) => out.push_str(&format!("[A {other} the app can't show to the model]")),
            None => {}
        }
    }
    if out.is_empty()
        && let Some(structured) = result.get("structuredContent")
    {
        out = structured.to_string();
    }
    if out.is_empty() {
        out = "(The tool returned nothing.)".into();
    }
    crate::tools::cap(&out, MAX_RESULT_CHARS)
}

/// One `key="value"` from a `WWW-Authenticate` header.
fn auth_param(header: &str, key: &str) -> Option<String> {
    let at = header.find(&format!("{key}="))?;
    let rest = &header[at + key.len() + 1..];
    let value = if let Some(quoted) = rest.strip_prefix('"') {
        &quoted[..quoted.find('"')?]
    } else {
        rest.split([',', ' ']).next()?
    };
    Some(value.to_owned())
}

/// A name the model can use for a server's tool: letters, digits, `_` and
/// `-`, the server's name first, at most 64 characters.
pub(crate) fn tool_name(server: &str, tool: &str) -> String {
    let clean = |text: &str, max: usize| -> String {
        let mut out: String = text
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        out.truncate(max);
        out.trim_matches('_').to_owned()
    };
    let server = clean(server, 20);
    let server = if server.is_empty() {
        "mcp".to_owned()
    } else {
        server
    };
    let mut name = format!("{server}__{}", clean(tool, 64));
    name.truncate(64);
    name
}

// ---------------------------------------------------------------------------
// Sign-in (OAuth 2.1 with PKCE)
// ---------------------------------------------------------------------------

/// Where and how to sign in for one server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuthServer {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub scope: Option<String>,
    /// The server's own name for itself, sent as `resource`.
    pub resource: String,
}

/// A sign-in under way: what the callback needs to finish it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pending {
    pub state: String,
    pub verifier: String,
    pub client_id: String,
    pub token_endpoint: String,
    pub resource: String,
    pub url: String,
}

/// Find the sign-in service for the server at `server_url`.
pub(crate) fn discover(
    agent: &ureq::Agent,
    server_url: &str,
    resource_metadata: Option<&str>,
) -> Result<AuthServer, String> {
    let (origin, path) = split_url(server_url)?;
    let mut candidates = Vec::new();
    if let Some(url) = resource_metadata.filter(|u| u.starts_with("https://")) {
        candidates.push(url.to_owned());
    }
    if !path.is_empty() && path != "/" {
        candidates.push(format!(
            "{origin}/.well-known/oauth-protected-resource{path}"
        ));
    }
    candidates.push(format!("{origin}/.well-known/oauth-protected-resource"));
    let resource_info = candidates.iter().find_map(|url| get_json(agent, url).ok());

    let (issuer, resource, scope) = match &resource_info {
        Some(info) => (
            info["authorization_servers"][0]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| origin.clone()),
            info["resource"].as_str().unwrap_or(server_url).to_owned(),
            info["scopes_supported"].as_array().map(|scopes| {
                scopes
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
        ),
        None => (origin.clone(), server_url.to_owned(), None),
    };

    let (issuer_origin, issuer_path) = split_url(&issuer)?;
    let issuer_path = issuer_path.trim_end_matches('/');
    let mut metadata_urls = Vec::new();
    for kind in ["oauth-authorization-server", "openid-configuration"] {
        if issuer_path.is_empty() {
            metadata_urls.push(format!("{issuer_origin}/.well-known/{kind}"));
        } else {
            metadata_urls.push(format!("{issuer_origin}/.well-known/{kind}{issuer_path}"));
            metadata_urls.push(format!("{issuer_origin}{issuer_path}/.well-known/{kind}"));
        }
    }
    let metadata = metadata_urls
        .iter()
        .find_map(|url| get_json(agent, url).ok())
        .ok_or("This server doesn't say how to sign in. Add a token from the service instead.")?;
    let endpoint = |k: &str| {
        metadata[k]
            .as_str()
            .filter(|u| u.starts_with("https://"))
            .map(str::to_owned)
    };
    Ok(AuthServer {
        authorization_endpoint: endpoint("authorization_endpoint")
            .ok_or("The sign-in service has no sign-in page.")?,
        token_endpoint: endpoint("token_endpoint")
            .ok_or("The sign-in service has no token address.")?,
        registration_endpoint: endpoint("registration_endpoint"),
        scope: scope.filter(|s| !s.is_empty()),
        resource,
    })
}

/// Register RAIN with the sign-in service and return its client id.
pub(crate) fn register(agent: &ureq::Agent, endpoint: &str) -> Result<String, String> {
    let body = json!({
        "client_name": "RAIN",
        "redirect_uris": [REDIRECT_URI],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    });
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    let response = agent
        .post(endpoint)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .send(&bytes[..])
        .map_err(|e| format!("Couldn't reach the sign-in service: {e}"))?;
    let status = response.status().as_u16();
    let json = read_json(response)?;
    if !(200..300).contains(&status) {
        let reason = json["error_description"]
            .as_str()
            .or(json["error"].as_str())
            .unwrap_or("");
        return Err(
            format!("The sign-in service wouldn't register RAIN ({status}). {reason}")
                .trim()
                .to_owned(),
        );
    }
    json["client_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "The sign-in service sent no client id.".into())
}

/// Start a sign-in: the page to open and what to keep until the callback.
pub(crate) fn begin(auth: &AuthServer, client_id: &str) -> Result<Pending, String> {
    let verifier = random_token(32)?;
    let state = random_token(16)?;
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    let mut query = form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("resource", &auth.resource);
    if let Some(scope) = &auth.scope {
        query.append_pair("scope", scope);
    }
    let sep = if auth.authorization_endpoint.contains('?') {
        '&'
    } else {
        '?'
    };
    Ok(Pending {
        url: format!("{}{sep}{}", auth.authorization_endpoint, query.finish()),
        state,
        verifier,
        client_id: client_id.to_owned(),
        token_endpoint: auth.token_endpoint.clone(),
        resource: auth.resource.clone(),
    })
}

/// What the sign-in page sent back: the code and state, or why it failed.
pub(crate) fn read_callback(url: &str) -> Result<(String, String), String> {
    let query = url
        .split_once('?')
        .map(|(_, q)| q.split('#').next().unwrap_or(q))
        .ok_or("The sign-in page sent nothing back.")?;
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            "error_description" => error = Some(value.into_owned()),
            "error" if error.is_none() => error = Some(value.into_owned()),
            _ => {}
        }
    }
    if let Some(error) = error {
        return Err(format!("Sign-in didn't finish: {error}"));
    }
    match (code, state) {
        (Some(code), Some(state)) => Ok((code, state)),
        _ => Err("The sign-in page sent back an incomplete answer.".into()),
    }
}

/// Swap the sign-in code for tokens.
pub(crate) fn exchange(
    agent: &ureq::Agent,
    pending: &Pending,
    code: &str,
    now: i64,
) -> Result<Tokens, String> {
    token_request(
        agent,
        &pending.token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", &pending.client_id),
            ("code_verifier", &pending.verifier),
            ("resource", &pending.resource),
        ],
        now,
        Tokens {
            token_endpoint: Some(pending.token_endpoint.clone()),
            client_id: Some(pending.client_id.clone()),
            resource: Some(pending.resource.clone()),
            ..Tokens::default()
        },
    )
}

/// Renew an access token that is running out.
pub(crate) fn refresh(agent: &ureq::Agent, old: &Tokens, now: i64) -> Result<Tokens, String> {
    let (Some(refresh), Some(endpoint)) = (&old.refresh, &old.token_endpoint) else {
        return Err("This connection can't renew its sign-in.".into());
    };
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.as_str()),
    ];
    if let Some(client_id) = &old.client_id {
        form.push(("client_id", client_id));
    }
    if let Some(resource) = &old.resource {
        form.push(("resource", resource));
    }
    let mut tokens = token_request(agent, endpoint, &form, now, old.clone())?;
    // Some services keep the same refresh token and don't send it again.
    if tokens.refresh.is_none() {
        tokens.refresh = old.refresh.clone();
    }
    Ok(tokens)
}

pub(crate) fn token_request(
    agent: &ureq::Agent,
    endpoint: &str,
    form: &[(&str, &str)],
    now: i64,
    base: Tokens,
) -> Result<Tokens, String> {
    let response = agent
        .post(endpoint)
        .header("accept", "application/json")
        .send_form(form.iter().copied())
        .map_err(|e| format!("Couldn't reach the sign-in service: {e}"))?;
    let status = response.status().as_u16();
    let json = read_json(response)?;
    if !(200..300).contains(&status) {
        let reason = json["error_description"]
            .as_str()
            .or(json["error"].as_str())
            .unwrap_or("");
        return Err(format!("The sign-in service said no ({status}). {reason}")
            .trim()
            .to_owned());
    }
    Ok(Tokens {
        access: json["access_token"]
            .as_str()
            .ok_or("The sign-in service sent no token.")?
            .to_owned(),
        refresh: json["refresh_token"].as_str().map(str::to_owned),
        expires_at: json["expires_in"].as_i64().map(|secs| now + secs),
        ..base
    })
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value, String> {
    let response = agent
        .get(url)
        .header("accept", "application/json")
        .call()
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&response.status().as_u16()) {
        return Err("not found".into());
    }
    read_json(response)
}

pub(crate) fn read_json(response: ureq::http::Response<ureq::Body>) -> Result<Value, String> {
    let mut raw = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(256 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&raw)
        .map_err(|_| "The sign-in service sent something unreadable.".into())
}

/// `https://host[:port]` and the path of an https address.
fn split_url(url: &str) -> Result<(String, String), String> {
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| format!("{url} isn't a web address."))?;
    if uri.scheme_str() != Some("https") {
        return Err("Connections must use an https:// address.".into());
    }
    let authority = uri.authority().ok_or("That address has no site in it.")?;
    Ok((
        format!("https://{authority}"),
        uri.path().trim_end_matches('/').to_owned(),
    ))
}

pub(crate) fn random_token(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| format!("The phone couldn't make a random code: {e}"))?;
    Ok(base64url(&buf))
}

/// Base64url without padding, as PKCE wants.
pub(crate) fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        let take = chunk.len() + 1;
        for i in 0..take {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_the_rfc_example() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            base64url(&Sha256::digest(verifier.as_bytes())),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(random_token(32).expect("random").len(), 43);
    }

    #[test]
    fn sign_in_page_address_carries_pkce_and_resource() {
        let auth = AuthServer {
            authorization_endpoint: "https://auth.example/authorize".into(),
            token_endpoint: "https://auth.example/token".into(),
            registration_endpoint: None,
            scope: Some("read write".into()),
            resource: "https://mcp.example/mcp".into(),
        };
        let pending = begin(&auth, "abc").expect("begin");
        assert!(
            pending
                .url
                .starts_with("https://auth.example/authorize?response_type=code&client_id=abc")
        );
        assert!(
            pending
                .url
                .contains("redirect_uri=in.saneai.rain%3A%2Foauth")
        );
        assert!(pending.url.contains("code_challenge_method=S256"));
        assert!(
            pending
                .url
                .contains("resource=https%3A%2F%2Fmcp.example%2Fmcp")
        );
        assert!(pending.url.contains("scope=read+write"));
        assert!(pending.url.contains(&format!("state={}", pending.state)));
        assert!(!pending.url.contains(&pending.verifier));
    }

    #[test]
    fn callback_gives_code_and_state_or_the_reason() {
        assert_eq!(
            read_callback("in.saneai.rain:/oauth?code=c1&state=s1"),
            Ok(("c1".into(), "s1".into()))
        );
        assert_eq!(
            read_callback(
                "in.saneai.rain:/oauth?error=access_denied&error_description=You+said+no"
            ),
            Err("Sign-in didn't finish: You said no".into())
        );
        assert!(read_callback("in.saneai.rain:/oauth").is_err());
    }

    #[test]
    fn tokens_round_trip_and_know_when_to_renew() {
        let tokens = Tokens {
            access: "a".into(),
            refresh: Some("r".into()),
            expires_at: Some(1_000),
            token_endpoint: Some("https://auth.example/token".into()),
            client_id: Some("c".into()),
            resource: None,
        };
        assert_eq!(
            Tokens::from_secret(&tokens.to_secret()),
            Some(tokens.clone())
        );
        assert!(!tokens.needs_refresh(100));
        assert!(tokens.needs_refresh(950));
        assert!(!Tokens::plain("x".into()).needs_refresh(i64::MAX - 100));
    }

    #[test]
    fn tool_names_are_safe_and_short() {
        assert_eq!(tool_name("Linear", "create_issue"), "linear__create_issue");
        assert_eq!(tool_name("My Notes!", "find.page"), "my_notes__find_page");
        assert!(tool_name(&"x".repeat(80), &"y".repeat(80)).len() <= 64);
        assert_eq!(tool_name("", "t"), "mcp__t");
    }

    #[test]
    fn tool_results_become_text() {
        let result = json!({ "content": [
            { "type": "text", "text": "Done." },
            { "type": "image", "data": "...", "mimeType": "image/png" },
            { "type": "resource", "resource": { "uri": "file:///a", "text": "body" } }
        ]});
        assert_eq!(
            result_text(&result),
            "Done.\n[A image the app can't show to the model]\nbody"
        );
        assert_eq!(
            result_text(&json!({ "content": [] })),
            "(The tool returned nothing.)"
        );
        assert_eq!(
            result_text(&json!({ "structuredContent": { "n": 1 } })),
            "{\"n\":1}"
        );
    }

    #[test]
    fn server_tools_read_from_the_list_and_the_cache() {
        let tool = McpTool::from_json(&json!({
            "name": "search",
            "description": "Find things",
            "annotations": { "readOnlyHint": true }
        }))
        .expect("tool");
        assert!(tool.read_only);
        assert_eq!(tool.input_schema, json!({ "type": "object" }));
        assert_eq!(McpTool::from_json(&tool.to_json()), Some(tool));
    }

    #[test]
    fn www_authenticate_gives_the_metadata_address() {
        let header = r#"Bearer error="invalid_token", resource_metadata="https://mcp.example/.well-known/oauth-protected-resource""#;
        assert_eq!(
            auth_param(header, "resource_metadata").as_deref(),
            Some("https://mcp.example/.well-known/oauth-protected-resource")
        );
        assert_eq!(auth_param("Bearer", "resource_metadata"), None);
    }

    #[test]
    fn event_streams_answer_with_the_matching_reply() {
        let stream = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n\
                      data: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"ok\":true}}\n\n";
        let mut reader = stream.as_bytes();
        let answer = read_stream(&mut reader, 7).expect("answer");
        assert_eq!(rpc_result(answer), Ok(json!({ "ok": true })));
        let error = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32601, "message": "No such tool" } });
        assert_eq!(
            rpc_result(error),
            Err(McpError::Failed("No such tool".into()))
        );
    }
}
