//! Streamable HTTP transport.
//!
//! Serves plain HTTP; TLS is expected to be terminated by a reverse proxy.
//! Routes:
//! - `POST|GET|DELETE /mcp`: MCP Streamable HTTP endpoint (bearer auth)
//! - `GET /healthz`: liveness probe (no auth)

use std::sync::Arc;

use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio_util::sync::CancellationToken;

use crate::{
    config::{ClientAuth, HttpConfig},
    forgejo,
    server::ForgejoServer,
};

pub async fn serve(
    config: HttpConfig,
    client: forgejo::Client,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let auth = config.client_auth()?;
    if matches!(auth, ClientAuth::Disabled) {
        tracing::warn!("client authentication is DISABLED; do not expose this server");
    }
    let app = router(
        client,
        auth,
        config.allowed_hosts.clone(),
        shutdown.child_token(),
    );

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, "serving MCP over HTTP at /mcp");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move { shutdown.cancelled_owned().await })
        .await?;
    Ok(())
}

pub fn router(
    client: forgejo::Client,
    auth: ClientAuth,
    allowed_hosts: Vec<String>,
    cancel: CancellationToken,
) -> Router {
    let mcp = StreamableHttpService::new(
        move || Ok(ForgejoServer::new(client.clone())),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_allowed_hosts(allowed_hosts)
            .with_cancellation_token(cancel),
    );

    let mcp_routes = Router::new()
        .route_service("/mcp", mcp)
        .layer(middleware::from_fn_with_state(Arc::new(auth), require_auth));

    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .merge(mcp_routes)
}

async fn require_auth(
    State(auth): State<Arc<ClientAuth>>,
    request: Request,
    next: Next,
) -> Response {
    let ClientAuth::Bearer(expected) = auth.as_ref() else {
        return next.run(request).await;
    };
    let presented = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            let (scheme, token) = v.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
        });
    match presented {
        Some(token) if constant_time_eq(token.as_bytes(), expected.as_bytes()) => {
            next.run(request).await
        }
        _ => (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            "unauthorized",
        )
            .into_response(),
    }
}

/// Compares two byte strings without short-circuiting on the first mismatch.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
