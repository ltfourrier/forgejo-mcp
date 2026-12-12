use std::sync::Arc;

use clap::Parser;
use rmcp::ServiceExt;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

use forgejo_mcp::{
    auth::Identity,
    config::{Cli, Command},
    forgejo, healthcheck, http,
    server::{ForgejoServer, parse_disabled_tools},
};

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Command::Healthcheck(config) = &cli.command {
        // Runs every few seconds in a container: stay quiet, report through the exit code.
        if let Err(e) = healthcheck::run(config) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    run(cli)
}

#[tokio::main]
async fn run(cli: Cli) -> anyhow::Result<()> {
    // Logs go to stderr: stdout carries the protocol in stdio mode.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let forgejo = cli.forgejo.validate()?;
    tracing::info!(url = %forgejo.base_url, "using Forgejo instance");
    let disabled = parse_disabled_tools(&cli.disabled_tools)?;
    if !disabled.is_empty() {
        tracing::info!(tools = ?disabled, "tools disabled for every client");
    }

    match cli.command {
        Command::Stdio => {
            let token = forgejo.require_token("for the stdio transport")?;
            let identity = Identity {
                name: "stdio".into(),
                client: forgejo::Client::new(&forgejo.base_url, token)?,
                disabled_tools: Arc::new(disabled),
            };
            let service = ForgejoServer::single_account(identity)
                .serve(rmcp::transport::stdio())
                .await?;
            service.waiting().await?;
        }
        Command::Http(config) => {
            let shutdown = CancellationToken::new();
            tokio::spawn({
                let shutdown = shutdown.clone();
                async move {
                    shutdown_signal().await;
                    tracing::info!("shutting down");
                    shutdown.cancel();
                }
            });
            http::serve(config, forgejo, disabled, shutdown).await?;
        }
        Command::Healthcheck(_) => unreachable!("handled before starting the runtime"),
    }
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
