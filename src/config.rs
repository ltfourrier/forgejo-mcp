//! Runtime configuration, read from command-line flags or environment variables.

use std::net::SocketAddr;

use clap::{Args, Parser, Subcommand};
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

    #[command(subcommand)]
    pub transport: Transport,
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
pub enum Transport {
    /// Serve MCP over stdin/stdout (for clients that spawn the server).
    Stdio,
    /// Serve MCP over Streamable HTTP. Plain HTTP only: terminate TLS in a reverse proxy.
    Http(HttpConfig),
}

#[derive(Debug, Clone, Args)]
pub struct HttpConfig {
    /// Address to listen on.
    #[arg(long, env = "MCP_BIND", default_value = "127.0.0.1:8080")]
    pub bind: SocketAddr,

    /// Bearer token MCP clients must send in the `Authorization` header.
    #[arg(long, env = "MCP_AUTH_TOKEN", hide_env_values = true)]
    pub auth_token: Option<String>,

    /// Serve without client authentication. Only for local development.
    #[arg(long, env = "MCP_NO_AUTH", conflicts_with = "auth_token")]
    pub no_auth: bool,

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
}

/// Validated Forgejo connection settings.
#[derive(Clone)]
pub struct Forgejo {
    pub base_url: Url,
    pub token: String,
}

impl std::fmt::Debug for Forgejo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forgejo")
            .field("base_url", &self.base_url.as_str())
            .field("token", &"<redacted>")
            .finish()
    }
}

impl ForgejoConfig {
    pub fn validate(self) -> anyhow::Result<Forgejo> {
        let base_url = self
            .forgejo_url
            .ok_or_else(|| anyhow::anyhow!("FORGEJO_URL (or --forgejo-url) is required"))?;
        let token = self
            .forgejo_token
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("FORGEJO_TOKEN (or --forgejo-token) is required"))?;
        anyhow::ensure!(
            matches!(base_url.scheme(), "http" | "https"),
            "FORGEJO_URL must be an http(s) URL"
        );
        Ok(Forgejo { base_url, token })
    }
}

/// How the HTTP transport authenticates MCP clients.
#[derive(Clone)]
pub enum ClientAuth {
    Bearer(String),
    Disabled,
}

impl HttpConfig {
    pub fn client_auth(&self) -> anyhow::Result<ClientAuth> {
        match (&self.auth_token, self.no_auth) {
            (_, true) => Ok(ClientAuth::Disabled),
            (Some(token), false) if token.len() >= 32 => Ok(ClientAuth::Bearer(token.clone())),
            (Some(_), false) => anyhow::bail!("MCP_AUTH_TOKEN must be at least 32 characters"),
            (None, false) => anyhow::bail!(
                "the HTTP transport requires MCP_AUTH_TOKEN (or --auth-token); \
                 pass --no-auth to run without authentication"
            ),
        }
    }
}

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
    fn forgejo_config_requires_url_and_token() {
        assert!(forgejo(None, Some("t")).validate().is_err());
        assert!(forgejo(Some("https://f.example"), None).validate().is_err());
        assert!(
            forgejo(Some("https://f.example"), Some("  "))
                .validate()
                .is_err()
        );
        assert!(
            forgejo(Some("ftp://f.example"), Some("t"))
                .validate()
                .is_err()
        );
        assert!(
            forgejo(Some("https://f.example"), Some("t"))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn debug_output_redacts_token() {
        let f = forgejo(Some("https://f.example"), Some("secret"))
            .validate()
            .unwrap();
        assert!(!format!("{f:?}").contains("secret"));
    }

    #[test]
    fn http_requires_auth_unless_disabled() {
        let cli = Cli::try_parse_from(["forgejo-mcp", "http"]).unwrap();
        let Transport::Http(http) = cli.transport else {
            panic!()
        };
        assert!(http.client_auth().is_err());

        let cli = Cli::try_parse_from(["forgejo-mcp", "http", "--auth-token", "short"]).unwrap();
        let Transport::Http(http) = cli.transport else {
            panic!()
        };
        assert!(http.client_auth().is_err());

        let cli = Cli::try_parse_from(["forgejo-mcp", "http", "--no-auth"]).unwrap();
        let Transport::Http(http) = cli.transport else {
            panic!()
        };
        assert!(matches!(http.client_auth().unwrap(), ClientAuth::Disabled));
    }
}
