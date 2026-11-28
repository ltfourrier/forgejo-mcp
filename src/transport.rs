use std::sync::Arc;
use std::time::Duration;

use rmcp::transport::stdio;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{
    SessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::ServiceExt;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::client::ForgejoClient;
use crate::config::HttpConfig;
use crate::server::ForgejoServer;

pub async fn serve_stdio(server: ForgejoServer) -> Result<(), Box<dyn std::error::Error>> {
    let service = server.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

pub async fn serve_http(
    client: ForgejoClient,
    http: &HttpConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut rmcp_config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(!http.stateless)
        .with_json_response(http.json_response)
        .with_sse_keep_alive(http.sse_keep_alive_secs.map(Duration::from_secs))
        .with_max_request_body_bytes(http.max_request_body_bytes)
        .with_cancellation_token(CancellationToken::new());
    if let Some(hosts) = &http.allowed_hosts {
        rmcp_config = rmcp_config.with_allowed_hosts(hosts.iter().cloned());
    }
    let cancellation = rmcp_config.cancellation_token.clone();
    if http.stateless {
        serve_with(
            client,
            Arc::new(NeverSessionManager::default()),
            rmcp_config,
            http,
            cancellation,
        )
        .await
    } else {
        serve_with(
            client,
            Arc::new(LocalSessionManager::default()),
            rmcp_config,
            http,
            cancellation,
        )
        .await
    }
}

async fn serve_with<M: SessionManager>(
    client: ForgejoClient,
    session_manager: Arc<M>,
    rmcp_config: StreamableHttpServerConfig,
    http: &HttpConfig,
    cancellation: CancellationToken,
) -> Result<(), Box<dyn std::error::Error>> {
    let service = StreamableHttpService::new(
        move || Ok(ForgejoServer::new(client.clone())),
        session_manager,
        rmcp_config,
    );
    let path = http.path.clone();
    let router = axum::Router::new()
        .route("/healthz", axum::routing::get(|| async { "ok" }))
        .nest_service(path.as_str(), service);
    let listener = TcpListener::bind(http.bind).await?;
    let addr = listener.local_addr()?;
    eprintln!("forgejo-mcp listening on http://{addr}{path} (streamable HTTP transport)");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal(cancellation))
        .await?;
    Ok(())
}

async fn shutdown_signal(cancellation: CancellationToken) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate =
            signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    cancellation.cancel();
}
