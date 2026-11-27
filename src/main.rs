use std::path::PathBuf;

use clap::Parser;
use forgejo_mcp::client::ForgejoClient;
use forgejo_mcp::config::{CliOverrides, TokenSource, Transport, load};
use forgejo_mcp::server::ForgejoServer;
use forgejo_mcp::transport;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "forgejo-mcp",
    version,
    about = "MCP server that exposes a Forgejo instance's /api/v1 REST API with the same tool surface as the GitHub MCP connector. Transport: stdio (default) or streamable HTTP; see --help and the README for configuration via flags, environment variables, or a TOML config file."
)]
struct Cli {
    /// Base URL of the Forgejo instance, e.g. https://codeberg.org or https://forge.example.org. '/api/v1' is appended automatically. Overrides FORGEJO_URL and the config file.
    #[arg(long)]
    url: Option<String>,
    /// Forgejo access token (personal access token). Sent as 'Authorization: token <token>'. Overrides FORGEJO_TOKEN / FORGEJO_ACCESS_TOKEN and the config file.
    #[arg(long)]
    token: Option<String>,
    /// Path to a TOML config file (e.g. forgejo-mcp.toml). Overrides FORGEJO_CONFIG. Defaults: ./forgejo-mcp.toml, then $XDG_CONFIG_HOME/forgejo-mcp/config.toml if present.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Transport to serve: 'stdio' (default) or 'http' (streamable HTTP). Overrides FORGEJO_TRANSPORT and the config file.
    #[arg(long, value_enum)]
    transport: Option<Transport>,
    /// Bind address for the HTTP transport, e.g. 127.0.0.1:8000. Overrides FORGEJO_HTTP__BIND and the config file.
    #[arg(long)]
    http_bind: Option<String>,
    /// Endpoint path for the HTTP transport (default /mcp). Overrides FORGEJO_HTTP__PATH and the config file.
    #[arg(long)]
    http_path: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let overrides = CliOverrides {
        url: cli.url,
        token: cli.token,
        config: cli.config,
        transport: cli.transport,
        http_bind: cli.http_bind,
        http_path: cli.http_path,
    };
    let cfg = match load(&overrides) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if cfg.token_source == TokenSource::File {
        eprintln!("warning: access token loaded from the config file; prefer --token or FORGEJO_TOKEN so the token is not written to disk");
    }
    let token = match cfg.token.filter(|t| !t.is_empty()) {
        Some(t) => t,
        None => {
            eprintln!(
                "error: a Forgejo access token is required: pass --token or set FORGEJO_TOKEN (or FORGEJO_ACCESS_TOKEN)"
            );
            std::process::exit(2);
        }
    };

    let client = ForgejoClient::new(&cfg.url, &token)?;
    match cfg.transport {
        Transport::Stdio => transport::serve_stdio(ForgejoServer::new(client)).await?,
        Transport::Http => transport::serve_http(client, &cfg.http).await?,
    }
    Ok(())
}
