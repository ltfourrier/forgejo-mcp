//! Streamable HTTP transport.
//!
//! Serves plain HTTP; TLS is expected to be terminated by a reverse proxy.
//! Routes:
//! - `POST|GET|DELETE /mcp`: MCP Streamable HTTP endpoint (bearer auth)
//! - `GET|POST /git/...`: git smart-HTTP proxy, see [`crate::git`]
//! - `GET /healthz`: liveness probe (no auth)

use std::{collections::BTreeSet, sync::Arc};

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
    auth::{Authenticator, Unauthorized},
    config::{Forgejo, HttpConfig},
    git,
    server::ForgejoServer,
};

pub async fn serve(
    config: HttpConfig,
    forgejo: Forgejo,
    globally_disabled: BTreeSet<String>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let auth = Authenticator::from_config(&config, &forgejo, &globally_disabled)?;
    tracing::info!(mode = ?config.auth_mode, "client authentication");
    if !auth.requires_credentials() {
        tracing::warn!("client authentication is DISABLED; do not expose this server");
    }
    let options = RouterOptions {
        globally_disabled,
        allowed_hosts: config.allowed_hosts.clone(),
        public_url: config.public_url.clone(),
    };
    let app = router(auth, options, shutdown.child_token());

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, "serving MCP over HTTP at /mcp");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move { shutdown.cancelled_owned().await })
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct RouterOptions {
    /// Must be the list the identities of the [`Authenticator`] were built
    /// with: those tools are removed from the server, on top of each
    /// identity's own list being enforced per request.
    pub globally_disabled: BTreeSet<String>,
    /// Accepted `Host` header values. Empty accepts any host.
    pub allowed_hosts: Vec<String>,
    /// Public base URL of this server, for git proxy clone URLs.
    pub public_url: Option<url::Url>,
}

pub fn router(auth: Authenticator, options: RouterOptions, cancel: CancellationToken) -> Router {
    let RouterOptions {
        globally_disabled,
        allowed_hosts,
        public_url,
    } = options;
    let auth = Arc::new(auth);
    let git_routes = git::routes(auth.clone(), Arc::new(allowed_hosts.clone()));

    // Sessions carry no credentials: each request's identity is attached by
    // `require_auth` and read by the tools from the request extensions.
    let mcp = StreamableHttpService::new(
        move || {
            Ok(ForgejoServer::per_request_identity(&globally_disabled)
                .with_public_url(public_url.clone()))
        },
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_allowed_hosts(allowed_hosts)
            .with_cancellation_token(cancel),
    );

    let mcp_routes = Router::new()
        .route_service("/mcp", mcp)
        .layer(middleware::from_fn_with_state(auth, require_auth));

    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .merge(mcp_routes)
        .merge(git_routes)
}

async fn require_auth(
    State(auth): State<Arc<Authenticator>>,
    mut request: Request,
    next: Next,
) -> Response {
    let bearer = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            let (scheme, token) = v.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
        });
    match auth.authenticate(bearer) {
        Ok(identity) => {
            tracing::debug!(agent = %identity.name, method = %request.method(), "authenticated request");
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Err(Unauthorized) => (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            "unauthorized",
        )
            .into_response(),
    }
}
