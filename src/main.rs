use clap::Parser;
use forgejo_mcp::client::ForgejoClient;
use forgejo_mcp::server::ForgejoServer;
use rmcp::{ServiceExt, transport::stdio};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "forgejo-mcp",
    version,
    about = "MCP server (stdio) that exposes a Forgejo instance's /api/v1 REST API with the same tool surface as the GitHub MCP connector"
)]
struct Cli {
    /// Base URL of the Forgejo instance, e.g. https://codeberg.org or https://forge.example.org. '/api/v1' is appended automatically.
    #[arg(long, env = "FORGEJO_URL", default_value = "https://codeberg.org")]
    url: String,
    /// Forgejo access token (personal access token). Sent as 'Authorization: token <token>'.
    #[arg(long, env = "FORGEJO_TOKEN")]
    token: Option<String>,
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
    let token = cli
        .token
        .or_else(|| std::env::var("FORGEJO_ACCESS_TOKEN").ok())
        .filter(|t| !t.is_empty());
    let token = match token {
        Some(t) => t,
        None => {
            eprintln!(
                "error: a Forgejo access token is required: pass --token or set FORGEJO_TOKEN (or FORGEJO_ACCESS_TOKEN)"
            );
            std::process::exit(2);
        }
    };

    let client = ForgejoClient::new(&cli.url, &token)?;
    let server = ForgejoServer::new(client);
    let service = server.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
