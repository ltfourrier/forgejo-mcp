//! Runtime configuration, read from command-line flags or environment variables.

use std::{
    collections::HashSet,
    net::SocketAddr,
    path::{Path, PathBuf},
};

use anyhow::Context;
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Deserialize;
use url::Url;

#[derive(Debug, Parser)]
#[command(
    name = "forgejo-mcp",
    version,
    about = "Model Context Protocol server for Forgejo"
)]
pub struct Cli {
    #[command(flatten)]
    pub forgejo: ForgejoConfig,

    /// Tools to disable for every client, e.g. `merge_pull_request`. A
    /// disabled tool is not listed and calls to it are rejected.
    #[arg(
        long = "disable-tool",
        env = "MCP_DISABLED_TOOLS",
        value_delimiter = ',',
        global = true
    )]
    pub disabled_tools: Vec<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Args)]
pub struct ForgejoConfig {
    /// Base URL of the Forgejo instance, e.g. https://forgejo.example.com
    #[arg(long, env = "FORGEJO_URL", global = true)]
    pub forgejo_url: Option<Url>,

    /// Access token used to call the Forgejo API.
    #[arg(long, env = "FORGEJO_TOKEN", hide_env_values = true, global = true)]
    pub forgejo_token: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Serve MCP over stdin/stdout (for clients that spawn the server).
    Stdio,
    /// Serve MCP over Streamable HTTP. Plain HTTP only: terminate TLS in a reverse proxy.
    Http(HttpConfig),
    /// Probe `/healthz` of a running HTTP server; exit 0 if healthy.
    /// For container health checks, where no curl or wget is available.
    Healthcheck(HealthcheckConfig),
}

#[derive(Debug, Clone, Args)]
pub struct HealthcheckConfig {
    /// Address the HTTP server listens on. An unspecified address
    /// (`0.0.0.0`, `::`) is probed on loopback.
    #[arg(long, env = "MCP_BIND", default_value = "127.0.0.1:8080")]
    pub bind: SocketAddr,

    /// Seconds to wait for an answer.
    #[arg(long, default_value_t = 3)]
    pub timeout: u64,
}

#[derive(Debug, Clone, Args)]
pub struct HttpConfig {
    /// Address to listen on.
    #[arg(long, env = "MCP_BIND", default_value = "127.0.0.1:8080")]
    pub bind: SocketAddr,

    /// How MCP clients authenticate, and which Forgejo account they act as.
    #[arg(long = "auth", env = "MCP_AUTH_MODE", value_enum, default_value_t = AuthMode::Static)]
    pub auth_mode: AuthMode,

    /// `static` mode: bearer token MCP clients must send.
    #[arg(long, env = "MCP_AUTH_TOKEN", hide_env_values = true)]
    pub auth_token: Option<String>,

    /// `token-map` mode: TOML file mapping client tokens to Forgejo tokens.
    #[arg(long, env = "MCP_TOKENS_FILE")]
    pub tokens_file: Option<PathBuf>,

    /// Host names (optionally `host:port`) accepted in the `Host` header.
    /// Set this to the public host name served by the reverse proxy.
    /// Protects against DNS rebinding; defaults to loopback names only.
    #[arg(
        long = "allowed-host",
        env = "MCP_ALLOWED_HOSTS",
        value_delimiter = ',',
        default_values_t = ["localhost".to_string(), "127.0.0.1".to_string(), "::1".to_string()]
    )]
    pub allowed_hosts: Vec<String>,

    /// Public base URL of this server, e.g. https://mcp.example.com. When
    /// set, get_repo returns the URL to clone through the git proxy.
    #[arg(long, env = "MCP_PUBLIC_URL")]
    pub public_url: Option<Url>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AuthMode {
    /// One client token (`MCP_AUTH_TOKEN`), one Forgejo account (`FORGEJO_TOKEN`).
    Static,
    /// Each client token maps to its own Forgejo token (`MCP_TOKENS_FILE`).
    TokenMap,
    /// No client authentication; everyone acts as `FORGEJO_TOKEN`. Local development only.
    None,
}

/// Validated Forgejo connection settings.
#[derive(Clone)]
pub struct Forgejo {
    pub base_url: Url,
    /// Server-wide token. Optional in HTTP modes where each client brings its own.
    pub token: Option<String>,
}

impl std::fmt::Debug for Forgejo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forgejo")
            .field("base_url", &self.base_url.as_str())
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl Forgejo {
    pub fn require_token(&self, why: &str) -> anyhow::Result<&str> {
        self.token
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("FORGEJO_TOKEN (or --forgejo-token) is required {why}"))
    }
}

impl ForgejoConfig {
    pub fn validate(self) -> anyhow::Result<Forgejo> {
        let base_url = self
            .forgejo_url
            .ok_or_else(|| anyhow::anyhow!("FORGEJO_URL (or --forgejo-url) is required"))?;
        anyhow::ensure!(
            matches!(base_url.scheme(), "http" | "https"),
            "FORGEJO_URL must be an http(s) URL"
        );
        let token = self.forgejo_token.filter(|t| !t.trim().is_empty());
        Ok(Forgejo { base_url, token })
    }
}

/// Minimum length of client tokens chosen by the operator.
pub const MIN_CLIENT_TOKEN_LEN: usize = 32;

/// Contents of the `token-map` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenMap {
    #[serde(rename = "agent", default)]
    pub agents: Vec<AgentEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentEntry {
    /// Label used in logs.
    pub name: String,
    /// Bearer token the agent sends to this server.
    pub client_token: String,
    /// Forgejo token used on the agent's behalf.
    pub forgejo_token: String,
    /// Tools disabled for this agent, on top of the server-wide list.
    #[serde(default)]
    pub disabled_tools: Vec<String>,
}

impl std::fmt::Debug for AgentEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentEntry")
            .field("name", &self.name)
            .field("disabled_tools", &self.disabled_tools)
            .finish_non_exhaustive()
    }
}

impl TokenMap {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        warn_if_world_readable(path);
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading tokens file {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("invalid tokens file {}", path.display()))
    }

    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let map: TokenMap = toml::from_str(text)?;
        map.check()?;
        Ok(map)
    }

    fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.agents.is_empty(), "tokens file defines no [[agent]]");
        let mut names = HashSet::new();
        let mut tokens = HashSet::new();
        for agent in &self.agents {
            anyhow::ensure!(!agent.name.trim().is_empty(), "an agent has an empty name");
            anyhow::ensure!(
                names.insert(&agent.name),
                "duplicate agent name {:?}",
                agent.name
            );
            anyhow::ensure!(
                agent.client_token.len() >= MIN_CLIENT_TOKEN_LEN,
                "agent {:?}: client_token must be at least {MIN_CLIENT_TOKEN_LEN} characters",
                agent.name
            );
            anyhow::ensure!(
                tokens.insert(&agent.client_token),
                "agent {:?}: client_token is used more than once",
                agent.name
            );
            anyhow::ensure!(
                !agent.forgejo_token.trim().is_empty(),
                "agent {:?}: forgejo_token is empty",
                agent.name
            );
        }
        Ok(())
    }
}

#[cfg(unix)]
fn warn_if_world_readable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path)
        && meta.permissions().mode() & 0o077 != 0
    {
        tracing::warn!(path = %path.display(), "tokens file is readable by group/others; chmod 600 it");
    }
}

#[cfg(not(unix))]
fn warn_if_world_readable(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn forgejo(url: Option<&str>, token: Option<&str>) -> ForgejoConfig {
        ForgejoConfig {
            forgejo_url: url.map(|u| u.parse().unwrap()),
            forgejo_token: token.map(String::from),
        }
    }

    #[test]
    fn forgejo_config_validation() {
        assert!(forgejo(None, Some("t")).validate().is_err());
        assert!(
            forgejo(Some("ftp://f.example"), Some("t"))
                .validate()
                .is_err()
        );
        let f = forgejo(Some("https://f.example"), Some("  "))
            .validate()
            .unwrap();
        assert!(f.token.is_none());
        let f = forgejo(Some("https://f.example"), Some("t"))
            .validate()
            .unwrap();
        assert_eq!(f.require_token("").unwrap(), "t");
    }

    #[test]
    fn debug_output_redacts_tokens() {
        let f = forgejo(Some("https://f.example"), Some("secret"))
            .validate()
            .unwrap();
        assert!(!format!("{f:?}").contains("secret"));
        let map: TokenMap = toml::from_str(&agent_toml("a", &"c".repeat(32), "secret")).unwrap();
        assert!(!format!("{map:?}").contains("secret"));
    }

    fn agent_toml(name: &str, client: &str, forgejo: &str) -> String {
        format!(
            "[[agent]]\nname = {name:?}\nclient_token = {client:?}\nforgejo_token = {forgejo:?}\n"
        )
    }

    #[test]
    fn token_map_validation() {
        let long = "x".repeat(32);
        let ok = |s: &str| {
            toml::from_str::<TokenMap>(s)
                .map_err(anyhow::Error::from)?
                .check()
        };

        assert!(ok(&agent_toml("a", &long, "f")).is_ok());
        assert!(ok("").is_err(), "no agents");
        assert!(
            ok(&agent_toml("a", "short", "f")).is_err(),
            "short client token"
        );
        assert!(
            ok(&agent_toml("a", &long, "")).is_err(),
            "empty forgejo token"
        );
        let dup_token = agent_toml("a", &long, "f") + &agent_toml("b", &long, "g");
        assert!(ok(&dup_token).is_err(), "duplicate client token");
        let dup_name = agent_toml("a", &long, "f") + &agent_toml("a", &"y".repeat(32), "g");
        assert!(ok(&dup_name).is_err(), "duplicate name");
        assert!(
            ok("[[agent]]\nname = \"a\"\nbogus = 1\n").is_err(),
            "unknown field"
        );
    }

    #[test]
    fn auth_mode_parsing() {
        let cli = Cli::try_parse_from(["forgejo-mcp", "http"]).unwrap();
        let Command::Http(http) = cli.command else {
            panic!()
        };
        assert_eq!(http.auth_mode, AuthMode::Static);

        let cli = Cli::try_parse_from(["forgejo-mcp", "http", "--auth", "token-map"]).unwrap();
        let Command::Http(http) = cli.command else {
            panic!()
        };
        assert_eq!(http.auth_mode, AuthMode::TokenMap);
    }

    #[test]
    fn disabled_tools_parsing() {
        let cli = Cli::try_parse_from(["forgejo-mcp", "stdio"]).unwrap();
        assert!(
            cli.disabled_tools.is_empty(),
            "every tool is enabled by default"
        );
        let cli = Cli::try_parse_from([
            "forgejo-mcp",
            "http",
            "--disable-tool",
            "merge_pull_request,update_pull_request",
        ])
        .unwrap();
        assert_eq!(
            cli.disabled_tools,
            ["merge_pull_request", "update_pull_request"]
        );

        let map = TokenMap::parse(&format!(
            "{}disabled_tools = [\"merge_pull_request\"]\n",
            agent_toml("a", &"x".repeat(32), "f")
        ))
        .unwrap();
        assert_eq!(map.agents[0].disabled_tools, ["merge_pull_request"]);
    }

    #[test]
    fn healthcheck_needs_no_forgejo_settings() {
        let cli =
            Cli::try_parse_from(["forgejo-mcp", "healthcheck", "--bind", "0.0.0.0:9000"]).unwrap();
        let Command::Healthcheck(hc) = cli.command else {
            panic!()
        };
        assert_eq!(hc.bind.port(), 9000);
    }
}
