use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use clap::ValueEnum;
use config::{Environment, File};
use serde::Deserialize;
use thiserror::Error;

pub const DEFAULT_URL: &str = "https://codeberg.org";
pub const DEFAULT_HTTP_BIND: &str = "127.0.0.1:8000";
pub const DEFAULT_HTTP_PATH: &str = "/mcp";
pub const DEFAULT_MAX_REQUEST_BODY_BYTES: usize = 4 * 1024 * 1024;

const KNOWN_ENV_KEYS: &[&str] = &[
    "FORGEJO_URL",
    "FORGEJO_TRANSPORT",
    "FORGEJO_HTTP__BIND",
    "FORGEJO_HTTP__PATH",
    "FORGEJO_HTTP__STATELESS",
    "FORGEJO_HTTP__JSON_RESPONSE",
    "FORGEJO_HTTP__SSE_KEEP_ALIVE_SECS",
    "FORGEJO_HTTP__MAX_REQUEST_BODY_BYTES",
    "FORGEJO_HTTP__ALLOWED_HOSTS",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    #[default]
    Stdio,
    Http,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenSource {
    Cli,
    Env,
    File,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpConfig {
    pub bind: SocketAddr,
    pub path: String,
    pub stateless: bool,
    pub json_response: bool,
    pub sse_keep_alive_secs: Option<u64>,
    pub max_request_body_bytes: usize,
    pub allowed_hosts: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub url: String,
    pub token: Option<String>,
    pub token_source: TokenSource,
    pub transport: Transport,
    pub http: HttpConfig,
}

#[derive(Clone, Debug, Default)]
pub struct CliOverrides {
    pub url: Option<String>,
    pub token: Option<String>,
    pub config: Option<PathBuf>,
    pub transport: Option<Transport>,
    pub http_bind: Option<String>,
    pub http_path: Option<String>,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid configuration: {0}")]
    Invalid(#[from] config::ConfigError),
    #[error("invalid http bind address '{0}': expected host:port, e.g. 127.0.0.1:8000")]
    BadBind(String),
    #[error("invalid http path '{0}': must start with '/'")]
    BadPath(String),
}

fn default_url() -> String {
    DEFAULT_URL.to_string()
}

fn default_bind() -> String {
    DEFAULT_HTTP_BIND.to_string()
}

fn default_path() -> String {
    DEFAULT_HTTP_PATH.to_string()
}

fn default_max_request_body_bytes() -> usize {
    DEFAULT_MAX_REQUEST_BODY_BYTES
}

fn default_sse_keep_alive_secs() -> Option<u64> {
    Some(15)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHttp {
    #[serde(default = "default_bind")]
    bind: String,
    #[serde(default = "default_path")]
    path: String,
    #[serde(default)]
    stateless: bool,
    #[serde(default)]
    json_response: bool,
    #[serde(default = "default_sse_keep_alive_secs")]
    sse_keep_alive_secs: Option<u64>,
    #[serde(default = "default_max_request_body_bytes")]
    max_request_body_bytes: usize,
    #[serde(default)]
    allowed_hosts: Option<String>,
}

impl Default for RawHttp {
    fn default() -> Self {
        Self {
            bind: default_bind(),
            path: default_path(),
            stateless: false,
            json_response: false,
            sse_keep_alive_secs: default_sse_keep_alive_secs(),
            max_request_body_bytes: default_max_request_body_bytes(),
            allowed_hosts: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default = "default_url")]
    url: String,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    transport: Transport,
    #[serde(default)]
    http: RawHttp,
}

pub fn load(cli: &CliOverrides) -> Result<Config, ConfigError> {
    let env: BTreeMap<String, String> = std::env::vars().collect();
    build(cli, &env)
}

pub fn build(cli: &CliOverrides, env: &BTreeMap<String, String>) -> Result<Config, ConfigError> {
    let mut builder = config::Config::builder();

    let config_path = cli
        .config
        .clone()
        .or_else(|| env.get("FORGEJO_CONFIG").filter(|p| !p.is_empty()).map(PathBuf::from));
    match config_path {
        Some(path) => {
            builder = builder.add_source(File::from(path.as_path()).required(true));
        }
        None => {
            if let Some(file) = xdg_config_file(env) {
                builder = builder.add_source(File::from(file).required(false));
            }
            builder = builder.add_source(File::with_name("forgejo-mcp").required(false));
        }
    }

    let env_source = env
        .iter()
        .filter(|(k, _)| KNOWN_ENV_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<config::Map<String, String>>();
    builder = builder.add_source(
        Environment::with_prefix("FORGEJO")
            .prefix_separator("_")
            .separator("__")
            .try_parsing(true)
            .ignore_empty(true)
            .source(Some(env_source)),
    );

    let raw: RawConfig = builder.build()?.try_deserialize()?;

    let env_token = ["FORGEJO_TOKEN", "FORGEJO_ACCESS_TOKEN"]
        .iter()
        .filter_map(|k| env.get(*k))
        .find(|t| !t.is_empty())
        .cloned();
    let (token, token_source) = if let Some(t) = cli.token.clone().filter(|t| !t.is_empty()) {
        (Some(t), TokenSource::Cli)
    } else if let Some(t) = env_token {
        (Some(t), TokenSource::Env)
    } else if let Some(t) = raw.token.clone().filter(|t| !t.is_empty()) {
        (Some(t), TokenSource::File)
    } else {
        (None, TokenSource::None)
    };

    let url = cli.url.clone().unwrap_or(raw.url);
    let transport = cli.transport.unwrap_or(raw.transport);
    let bind = cli.http_bind.clone().unwrap_or(raw.http.bind);
    let path = cli.http_path.clone().unwrap_or(raw.http.path);

    let bind: SocketAddr = bind
        .parse()
        .map_err(|_| ConfigError::BadBind(bind.clone()))?;
    if !path.starts_with('/') {
        return Err(ConfigError::BadPath(path.clone()));
    }
    let sse_keep_alive_secs = match raw.http.sse_keep_alive_secs {
        Some(0) => None,
        other => other,
    };
    let allowed_hosts = raw
        .http
        .allowed_hosts
        .map(|s| {
            s.split(',')
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty());

    Ok(Config {
        url,
        token,
        token_source,
        transport,
        http: HttpConfig {
            bind,
            path,
            stateless: raw.http.stateless,
            json_response: raw.http.json_response,
            sse_keep_alive_secs,
            max_request_body_bytes: raw.http.max_request_body_bytes,
            allowed_hosts,
        },
    })
}

fn xdg_config_file(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let from = |k: &str| env.get(k).cloned().or_else(|| std::env::var(k).ok());
    let base = from("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| {
        from("HOME").map(|h| PathBuf::from(h).join(".config"))
    })?;
    Some(base.join("forgejo-mcp").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn write_config(dir: &tempfile::TempDir, body: &str) -> PathBuf {
        let path = dir.path().join("forgejo-mcp.toml");
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn defaults_when_nothing_is_set() {
        let cfg = build(&CliOverrides::default(), &env(&[])).unwrap();
        assert_eq!(cfg.url, DEFAULT_URL);
        assert_eq!(cfg.transport, Transport::Stdio);
        assert_eq!(cfg.token, None);
        assert_eq!(cfg.token_source, TokenSource::None);
        assert_eq!(cfg.http.bind, "127.0.0.1:8000".parse().unwrap());
        assert_eq!(cfg.http.path, "/mcp");
        assert!(!cfg.http.stateless);
        assert_eq!(cfg.http.max_request_body_bytes, DEFAULT_MAX_REQUEST_BODY_BYTES);
        assert_eq!(cfg.http.sse_keep_alive_secs, Some(15));
        assert_eq!(cfg.http.allowed_hosts, None);
    }

    #[test]
    fn file_config_is_loaded_from_explicit_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            &dir,
            r#"
url = "https://forge.example.org"
token = "file-token"
transport = "http"
[http]
bind = "127.0.0.1:9000"
path = "/api/mcp"
stateless = true
sse_keep_alive_secs = 30
max_request_body_bytes = 1024
allowed_hosts = "example.org, example.org:8443"
"#,
        );
        let cli = CliOverrides {
            config: Some(path),
            ..Default::default()
        };
        let cfg = build(&cli, &env(&[])).unwrap();
        assert_eq!(cfg.url, "https://forge.example.org");
        assert_eq!(cfg.token.as_deref(), Some("file-token"));
        assert_eq!(cfg.token_source, TokenSource::File);
        assert_eq!(cfg.transport, Transport::Http);
        assert_eq!(cfg.http.bind, "127.0.0.1:9000".parse().unwrap());
        assert_eq!(cfg.http.path, "/api/mcp");
        assert!(cfg.http.stateless);
        assert_eq!(cfg.http.sse_keep_alive_secs, Some(30));
        assert_eq!(cfg.http.max_request_body_bytes, 1024);
        assert_eq!(
            cfg.http.allowed_hosts,
            Some(vec!["example.org".to_string(), "example.org:8443".to_string()])
        );
    }

    #[test]
    fn missing_explicit_config_file_is_an_error() {
        let cli = CliOverrides {
            config: Some(PathBuf::from("/nonexistent/forgejo-mcp.toml")),
            ..Default::default()
        };
        assert!(build(&cli, &env(&[])).is_err());
    }

    #[test]
    fn unknown_keys_in_file_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(&dir, "bogus_key = 1\n");
        let cli = CliOverrides {
            config: Some(path),
            ..Default::default()
        };
        assert!(build(&cli, &env(&[])).is_err());
    }

    #[test]
    fn env_overrides_file_and_cli_overrides_env() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(&dir, "url = \"https://from-file.example.org\"\ntransport = \"http\"\n");
        let env = env(&[
            ("FORGEJO_URL", "https://from-env.example.org"),
            ("FORGEJO_HTTP__BIND", "127.0.0.1:7000"),
            ("FORGEJO_HTTP__STATELESS", "true"),
        ]);
        let cli = CliOverrides {
            config: Some(path),
            ..Default::default()
        };
        let cfg = build(&cli, &env).unwrap();
        assert_eq!(cfg.url, "https://from-env.example.org");
        assert_eq!(cfg.transport, Transport::Http);
        assert_eq!(cfg.http.bind, "127.0.0.1:7000".parse().unwrap());
        assert!(cfg.http.stateless);

        let cli = CliOverrides {
            config: cli.config.clone(),
            url: Some("https://from-cli.example.org".to_string()),
            transport: Some(Transport::Stdio),
            http_bind: Some("127.0.0.1:6000".to_string()),
            ..Default::default()
        };
        let cfg = build(&cli, &env).unwrap();
        assert_eq!(cfg.url, "https://from-cli.example.org");
        assert_eq!(cfg.transport, Transport::Stdio);
        assert_eq!(cfg.http.bind, "127.0.0.1:6000".parse().unwrap());
    }

    #[test]
    fn token_precedence_cli_env_env_alias_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(&dir, "token = \"file-token\"\n");

        let e = env(&[("FORGEJO_ACCESS_TOKEN", "alias-token")]);
        let cfg = build(
            &CliOverrides {
                config: Some(path.clone()),
                ..Default::default()
            },
            &e,
        )
        .unwrap();
        assert_eq!(cfg.token.as_deref(), Some("alias-token"));
        assert_eq!(cfg.token_source, TokenSource::Env);

        let e = env(&[
            ("FORGEJO_TOKEN", "main-token"),
            ("FORGEJO_ACCESS_TOKEN", "alias-token"),
        ]);
        let cfg = build(
            &CliOverrides {
                config: Some(path.clone()),
                ..Default::default()
            },
            &e,
        )
        .unwrap();
        assert_eq!(cfg.token.as_deref(), Some("main-token"));

        let e = env(&[("FORGEJO_TOKEN", ""), ("FORGEJO_ACCESS_TOKEN", "alias-token")]);
        let cfg = build(
            &CliOverrides {
                config: Some(path.clone()),
                ..Default::default()
            },
            &e,
        )
        .unwrap();
        assert_eq!(cfg.token.as_deref(), Some("alias-token"));

        let cfg = build(
            &CliOverrides {
                config: Some(path.clone()),
                token: Some("cli-token".to_string()),
                ..Default::default()
            },
            &e,
        )
        .unwrap();
        assert_eq!(cfg.token.as_deref(), Some("cli-token"));
        assert_eq!(cfg.token_source, TokenSource::Cli);

        let cfg = build(
            &CliOverrides {
                config: Some(path),
                ..Default::default()
            },
            &env(&[]),
        )
        .unwrap();
        assert_eq!(cfg.token.as_deref(), Some("file-token"));
        assert_eq!(cfg.token_source, TokenSource::File);
    }

    #[test]
    fn sse_keep_alive_zero_disables() {
        let e = env(&[("FORGEJO_HTTP__SSE_KEEP_ALIVE_SECS", "0")]);
        let cfg = build(&CliOverrides::default(), &e).unwrap();
        assert_eq!(cfg.http.sse_keep_alive_secs, None);
    }

    #[test]
    fn invalid_values_are_rejected() {
        let e = env(&[("FORGEJO_TRANSPORT", "grpc")]);
        assert!(build(&CliOverrides::default(), &e).is_err());

        let e = env(&[("FORGEJO_HTTP__BIND", "not-an-addr")]);
        assert!(build(&CliOverrides::default(), &e).is_err());

        let e = env(&[("FORGEJO_HTTP__PATH", "mcp")]);
        assert!(build(&CliOverrides::default(), &e).is_err());
    }

    #[test]
    fn unrelated_forgejo_env_vars_are_ignored() {
        let e = env(&[
            ("FORGEJO_SOMETHING_ELSE", "x"),
            ("FORGEJO_ACCESS_TOKEN", "tok"),
            ("PATH", "/usr/bin"),
        ]);
        let cfg = build(&CliOverrides::default(), &e).unwrap();
        assert_eq!(cfg.url, DEFAULT_URL);
        assert_eq!(cfg.token.as_deref(), Some("tok"));
    }
}
