//! Layered configuration for Rain.
//!
//! Values are read in this order, each layer overriding the one before:
//!
//! 1. Built-in defaults ([`Config::default`]).
//! 2. A TOML file: the path in `RAIN_CONFIG`, or `rain.toml` in the working
//!    directory. The file is optional.
//! 3. Environment variables prefixed `RAIN_`, with `__` between nested keys,
//!    for example `RAIN_SERVER__PORT=8080` or `RAIN_DATABASE__URL=...`.
//!
//! Secrets such as API keys only ever come from the environment (or a local
//! `.env` file that is never committed). See `.env.example`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use figment::{
    Figment,
    providers::{Env, Format, Serialized, Toml},
};
use serde::{Deserialize, Serialize};

/// Environment variable that points at the TOML config file.
pub const CONFIG_PATH_ENV: &str = "RAIN_CONFIG";
/// Config file read when `RAIN_CONFIG` is not set.
pub const DEFAULT_CONFIG_PATH: &str = "rain.toml";

/// Everything the server needs to start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub log: LogConfig,
}

/// Where the HTTP server listens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub host: IpAddr,
    pub port: u16,
    /// Mark the sign-in cookie `Secure`, so browsers send it only over
    /// HTTPS (and to `localhost`). Turn off only to test over plain HTTP on
    /// another machine.
    pub secure_cookies: bool,
    /// Take the client's address from the last `X-Forwarded-For` entry.
    /// Turn on only behind a reverse proxy (Caddy) that sets it, or anyone
    /// could dodge the sign-in rate limit by sending the header themselves.
    pub trust_forwarded_for: bool,
}

/// SQLite settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    /// A `sqlite:` URL, for example `sqlite://data/rain.db`.
    pub url: String,
    pub max_connections: u32,
}

/// Logging settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogConfig {
    /// A `tracing` filter such as `info` or `rain_gateway=debug,info`.
    /// `RUST_LOG`, when set, wins over this.
    pub filter: String,
    /// Log as JSON lines instead of human-readable text.
    pub json: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 3000,
            secure_cookies: true,
            trust_forwarded_for: false,
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "sqlite://data/rain.db".to_owned(),
            max_connections: 8,
        }
    }
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            filter: "info".to_owned(),
            json: false,
        }
    }
}

impl ServerConfig {
    /// The socket address to bind.
    pub fn addr(&self) -> SocketAddr {
        SocketAddr::new(self.host, self.port)
    }
}

/// Config could not be read or did not parse.
#[derive(Debug, thiserror::Error)]
#[error("invalid configuration: {0}")]
pub struct ConfigError(#[from] Box<figment::Error>);

impl Config {
    /// The layered figment: defaults, then the TOML file, then `RAIN_*` env.
    pub fn figment() -> Figment {
        let path =
            std::env::var(CONFIG_PATH_ENV).unwrap_or_else(|_| DEFAULT_CONFIG_PATH.to_owned());
        Figment::from(Serialized::defaults(Config::default()))
            .merge(Toml::file(path))
            .merge(Env::prefixed("RAIN_").split("__"))
    }

    /// Load config from the default layers.
    pub fn load() -> Result<Self, ConfigError> {
        Self::from_figment(Self::figment())
    }

    /// Extract config from any figment (used by tests and the CLI).
    pub fn from_figment(figment: Figment) -> Result<Self, ConfigError> {
        figment.extract().map_err(|e| ConfigError(Box::new(e)))
    }
}

#[cfg(test)]
// figment's test Jail returns its own large error type; that is fine in tests.
#[allow(clippy::result_large_err)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_with_no_file_or_env() {
        figment::Jail::expect_with(|_jail| {
            let config = Config::load().expect("defaults load");
            assert_eq!(config, Config::default());
            assert_eq!(config.server.addr().to_string(), "127.0.0.1:3000");
            Ok(())
        });
    }

    #[test]
    fn file_then_env_override_defaults() {
        figment::Jail::expect_with(|jail| {
            jail.create_file(
                "rain.toml",
                r#"
                [server]
                port = 4000
                [database]
                url = "sqlite://from-file.db"
                "#,
            )?;
            jail.set_env("RAIN_SERVER__PORT", "5000");

            let config = Config::load().expect("layered load");
            assert_eq!(config.server.port, 5000, "env wins over file");
            assert_eq!(
                config.database.url, "sqlite://from-file.db",
                "file wins over default"
            );
            assert_eq!(config.log.filter, "info", "untouched default stays");
            Ok(())
        });
    }

    #[test]
    fn config_path_env_points_at_another_file() {
        figment::Jail::expect_with(|jail| {
            jail.create_file("custom.toml", "[server]\nport = 4100\n")?;
            jail.set_env(CONFIG_PATH_ENV, "custom.toml");
            assert_eq!(Config::load().expect("custom file").server.port, 4100);
            Ok(())
        });
    }
}
