//! Mira adds and signs in to connections from chat: a ready-made one by
//! name, or any MCP server by its address. Sign-in always happens on the
//! service's own page, opened in the phone's browser, so Mira never sees a
//! password. Only on the person's own turn.

use serde_json::{Value, json};

use crate::apps::{AppKind, CatalogAuth, connection_catalog};
use crate::{ConnectionStatus, RainCore, Tool, ToolHost, ToolResult, Toolkit, assist};

pub(crate) const CONNECTIONS: &str = "connections";

pub(crate) fn tool() -> Tool {
    assist::tool(
        CONNECTIONS,
        "The services RAIN connects to (MCP servers), and Google or Microsoft mail and calendar.\n\
         - list: what's connected and what can be added.\n\
         - add: `name` of a ready-made one, or `url` (https) of any MCP server with a `name`. \
         RAIN connects it and opens the service's own sign-in page when it needs one.\n\
         - sign_in: `name`; opens its sign-in page again.\n\
         - remove: `name`, only when they ask.\n\
         - pause / resume: `name`; stops or starts you reading it on your own every so often \
         (new connections are read on their own by default).\n\
         Add or sign in only when they ask. They sign in themselves on the page; never ask for a \
         password. A service that needs a token: they paste it in Connections, never in chat.",
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["list", "add", "sign_in", "remove", "pause", "resume"] },
                "name": { "type": "string" },
                "url": { "type": "string" }
            },
            "required": ["action"]
        }),
    )
}

fn result(id: &str, content: String, is_error: bool) -> ToolResult {
    ToolResult {
        call_id: id.to_owned(),
        content,
        is_error,
    }
}

fn same(a: &str, b: &str) -> bool {
    let k = |t: &str| {
        t.to_lowercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
    };
    let (a, b) = (k(a), k(b));
    !a.is_empty() && (a == b || a.starts_with(&b) || b.starts_with(&a))
}

fn app_kind(name: &str) -> Option<AppKind> {
    let n = name.to_lowercase();
    if ["google", "gmail", "google calendar", "gcal"]
        .iter()
        .any(|w| n.contains(w))
    {
        Some(AppKind::Google)
    } else if ["microsoft", "outlook", "office", "hotmail"]
        .iter()
        .any(|w| n.contains(w))
    {
        Some(AppKind::Microsoft)
    } else {
        None
    }
}

fn status_words(s: &ConnectionStatus) -> String {
    match s {
        ConnectionStatus::Ready => "connected".into(),
        ConnectionStatus::NeedsSignIn => "needs sign-in".into(),
        ConnectionStatus::Failed { reason } => format!("failed: {reason}"),
        ConnectionStatus::NotChecked => "not checked yet".into(),
    }
}

impl RainCore {
    pub(crate) fn connections_call(
        &self,
        id: &str,
        input: &Value,
        kit: &Toolkit,
        host: Option<&dyn ToolHost>,
    ) -> ToolResult {
        let get = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let act = get("action").unwrap_or_else(|| "list".into());
        let name = get("name");
        let url = get("url");
        if act == "list" {
            return result(id, self.connections_list(), false);
        }
        let Some(host) = host else {
            return result(
                id,
                "Connections can only change while the person is here.".into(),
                true,
            );
        };
        if kit.asked.trim().is_empty() {
            return result(
                id,
                "Connections change only when the person asks in chat.".into(),
                true,
            );
        }
        let out = match act.as_str() {
            "add" | "connect" => self.connection_add(name, url, host),
            "sign_in" | "signin" | "login" | "reconnect" => {
                let Some(name) = name else {
                    return result(id, "sign_in needs `name`.".into(), true);
                };
                self.connection_sign_in(&name, host)
            }
            "remove" | "delete" | "disconnect" => {
                let Some(name) = name else {
                    return result(id, "remove needs `name`.".into(), true);
                };
                self.connection_remove(&name, host)
            }
            "pause" | "resume" => {
                let Some(name) = name else {
                    return result(id, format!("{act} needs `name`."), true);
                };
                self.connection_watch(&name, act == "resume")
            }
            other => Err(format!(
                "\"{other}\" isn't an action: list, add, sign_in, remove, pause or resume."
            )),
        };
        match out {
            Ok(line) => result(id, line, false),
            Err(line) => result(id, line, true),
        }
    }

    fn connections_list(&self) -> String {
        let servers = self.mcp_servers().unwrap_or_default();
        let mut lines = vec!["Connected:".to_owned()];
        if let Ok(apps) = self.app_links() {
            for a in apps.iter().filter(|a| a.linked) {
                lines.push(format!(
                    "- {} ({}): {}",
                    a.name,
                    a.account,
                    status_words(&a.status)
                ));
            }
        }
        for s in &servers {
            lines.push(format!(
                "- {}: {}{}, {} tools",
                s.name,
                status_words(&s.status),
                if s.enabled { "" } else { ", turned off" },
                s.tools.len()
            ));
            if self
                .setting(format!("{}{}", crate::nudge::WATCH_OFF, s.id))
                .ok()
                .flatten()
                .is_some()
            {
                lines.push("  (paused: you don't read it on your own)".into());
            }
        }
        if lines.len() == 1 {
            lines.push("- nothing yet".into());
        }
        lines.push("Can be added:".into());
        if let Ok(apps) = self.app_links() {
            for a in apps.iter().filter(|a| !a.linked) {
                if a.available {
                    lines.push(format!("- {}: {}", a.name, a.detail));
                } else {
                    lines.push(format!(
                        "- {}: {} (not set up in this build yet)",
                        a.name, a.detail
                    ));
                }
            }
        }
        for c in connection_catalog() {
            if servers.iter().any(|s| same(&s.name, &c.name)) {
                continue;
            }
            let how = match &c.auth {
                CatalogAuth::SignIn => "",
                CatalogAuth::Token { .. } => " (needs a token, pasted in Connections)",
                CatalogAuth::Address { .. } => " (needs their own address)",
            };
            lines.push(format!("- {}: {}{how}", c.name, c.detail));
        }
        lines.push("- Any other MCP server by its https address.".into());
        lines.join("\n")
    }

    fn open_sign_in(
        &self,
        server_id: &str,
        name: &str,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        let page = self
            .start_mcp_sign_in(server_id.to_owned())
            .map_err(|e| e.to_string())?;
        if host.open_link(page) {
            Ok(format!(
                "{name} is added. Its sign-in page is open: they sign in there, and RAIN connects it when they come back."
            ))
        } else {
            Err(format!(
                "{name} is added, but its sign-in page couldn't open. They can sign in from Connections."
            ))
        }
    }

    fn connection_add(
        &self,
        name: Option<String>,
        url: Option<String>,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        // Google and Microsoft sign in by RAIN's own app, not as MCP servers.
        if url.is_none()
            && let Some(kind) = name.as_deref().and_then(app_kind)
        {
            let page = self.start_app_sign_in(kind).map_err(|e| e.to_string())?;
            return if host.open_link(page) {
                Ok(format!(
                    "The {} sign-in page is open: they sign in there.",
                    kind.name()
                ))
            } else {
                Err("The sign-in page couldn't open. They can sign in from Connections.".into())
            };
        }
        let servers = self.mcp_servers().unwrap_or_default();
        let (name, url) = match (name, url) {
            (Some(name), Some(url)) => (name, url),
            (None, Some(url)) => {
                let host_name = url
                    .trim_start_matches("https://")
                    .split('/')
                    .next()
                    .unwrap_or("Connection")
                    .trim_start_matches("mcp.")
                    .to_owned();
                (host_name, url)
            }
            (Some(name), None) => {
                let Some(c) = connection_catalog()
                    .into_iter()
                    .find(|c| same(&c.name, &name))
                else {
                    return Err(format!(
                        "\"{name}\" isn't a ready-made connection. Ask for its MCP server address (https), or list what can be added."
                    ));
                };
                match c.auth {
                    CatalogAuth::SignIn => (c.name, c.url),
                    CatalogAuth::Token { hint, .. } => {
                        return Err(format!(
                            "{} needs {hint}. They add it in Connections, where it's kept safe; never paste it in chat.",
                            c.name
                        ));
                    }
                    CatalogAuth::Address { hint, .. } => {
                        return Err(format!(
                            "{} needs {hint}: ask them for it, then add with `url`.",
                            c.name
                        ));
                    }
                }
            }
            (None, None) => return Err("add needs `name` or `url`.".into()),
        };
        if let Some(have) = servers
            .iter()
            .find(|s| same(&s.name, &name) || s.url == url)
        {
            return match have.status {
                ConnectionStatus::Ready => Ok(format!("{} is already connected.", have.name)),
                _ => self.open_sign_in(&have.id, &have.name, host),
            };
        }
        let added = self
            .add_server(name, url, None, host)
            .map_err(|e| e.to_string())?;
        match &added.status {
            ConnectionStatus::Ready => Ok(format!(
                "{} is connected, with {} tools.",
                added.name,
                added.tools.len()
            )),
            ConnectionStatus::NeedsSignIn => self.open_sign_in(&added.id, &added.name, host),
            ConnectionStatus::Failed { reason } => {
                Err(format!("{} couldn't connect: {reason}", added.name))
            }
            ConnectionStatus::NotChecked => Ok(format!("{} is added.", added.name)),
        }
    }

    fn connection_sign_in(&self, name: &str, host: &dyn ToolHost) -> Result<String, String> {
        if app_kind(name).is_some()
            && !self
                .mcp_servers()
                .unwrap_or_default()
                .iter()
                .any(|s| same(&s.name, name))
        {
            return self.connection_add(Some(name.to_owned()), None, host);
        }
        let servers = self.mcp_servers().unwrap_or_default();
        let Some(s) = servers.iter().find(|s| same(&s.name, name)) else {
            return self.connection_add(Some(name.to_owned()), None, host);
        };
        self.open_sign_in(&s.id, &s.name, host)
    }

    fn connection_remove(&self, name: &str, host: &dyn ToolHost) -> Result<String, String> {
        let servers = self.mcp_servers().unwrap_or_default();
        let Some(s) = servers.iter().find(|s| same(&s.name, name)) else {
            return Err(format!("There's no connection called {name}."));
        };
        self.db()
            .execute(
                "DELETE FROM mcp_server WHERE id = ?1",
                rusqlite::params![s.id],
            )
            .map_err(|e| e.to_string())?;
        host.save_secret(crate::server_secret(&s.id), None);
        Ok(format!("{} is removed, with its sign-in.", s.name))
    }
}

impl RainCore {
    fn connection_watch(&self, name: &str, on: bool) -> Result<String, String> {
        let servers = self.mcp_servers().unwrap_or_default();
        let Some(s) = servers.iter().find(|s| same(&s.name, name)) else {
            return Err(format!("There's no connection called {name}."));
        };
        self.set_connection_reads_on_its_own(s.id.clone(), on)
            .map_err(|e| e.to_string())?;
        Ok(if on {
            format!("You'll read {} on your own again, every so often.", s.name)
        } else {
            format!(
                "{} is paused: you won't read it on your own until they say.",
                s.name
            )
        })
    }
}

#[uniffi::export]
impl RainCore {
    /// True when Mira reads this connection on her own, on the heartbeat.
    pub fn connection_reads_on_its_own(&self, id: String) -> bool {
        self.setting(format!("{}{id}", crate::nudge::WATCH_OFF))
            .ok()
            .flatten()
            .is_none()
    }

    /// Let Mira read this connection on her own, or pause that.
    pub fn set_connection_reads_on_its_own(
        &self,
        id: String,
        on: bool,
    ) -> Result<(), crate::RainError> {
        let key = format!("{}{id}", crate::nudge::WATCH_OFF);
        if on {
            self.db()
                .execute("DELETE FROM setting WHERE key = ?1", rusqlite::params![key])?;
            Ok(())
        } else {
            self.set_setting(key, "1".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_loosely() {
        assert!(same("notion", "Notion"));
        assert!(same("Otter", "Otter.ai"));
        assert!(!same("", "Notion"));
        assert_eq!(app_kind("my Gmail"), Some(AppKind::Google));
        assert_eq!(app_kind("Outlook mail"), Some(AppKind::Microsoft));
        assert_eq!(app_kind("Notion"), None);
    }
}
