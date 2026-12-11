//! End-to-end tests of the HTTP transport against a mock Forgejo API.

use axum::{
    Json, Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
    routing::get,
};
use forgejo_mcp::{
    config::{ClientAuth, Forgejo},
    forgejo, http,
};
use rmcp::{
    ServiceExt,
    model::{CallToolRequestParams, ClientConfig},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

const MCP_TOKEN: &str = "test-token-0123456789abcdef0123456789";
const FORGEJO_TOKEN: &str = "forgejo-secret";

/// Serves `router` on an ephemeral loopback port and returns its address.
async fn spawn(router: Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

/// A fake Forgejo that answers `GET /api/v1/user` when given the right token.
async fn mock_forgejo() -> std::net::SocketAddr {
    spawn(Router::new().route(
        "/api/v1/user",
        get(|headers: HeaderMap| async move {
            let expected = format!("token {FORGEJO_TOKEN}");
            if headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(&expected) {
                Ok(Json(serde_json::json!({ "id": 1, "login": "alice" })))
            } else {
                Err((
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({ "message": "bad token" })),
                ))
            }
        }),
    ))
    .await
}

fn app(forgejo_addr: std::net::SocketAddr, forgejo_token: &str) -> Router {
    let client = forgejo::Client::new(&Forgejo {
        base_url: format!("http://{forgejo_addr}").parse().unwrap(),
        token: forgejo_token.into(),
    })
    .unwrap();
    http::router(
        client,
        ClientAuth::Bearer(MCP_TOKEN.into()),
        vec!["127.0.0.1".into(), "localhost".into()],
        CancellationToken::new(),
    )
}

async fn status_of(app: Router, request: Request<Body>) -> StatusCode {
    app.oneshot(request).await.unwrap().status()
}

#[tokio::test]
async fn healthz_needs_no_auth() {
    let app = app(mock_forgejo().await, FORGEJO_TOKEN);
    let req = Request::get("/healthz").body(Body::empty()).unwrap();
    assert_eq!(status_of(app, req).await, StatusCode::OK);
}

#[tokio::test]
async fn mcp_rejects_missing_or_wrong_token() {
    let app = app(mock_forgejo().await, FORGEJO_TOKEN);
    for auth in [
        None,
        Some("Bearer nope"),
        Some(&*format!("Basic {MCP_TOKEN}")),
    ] {
        let mut req = Request::post("/mcp").header("host", "localhost");
        if let Some(auth) = auth {
            req = req.header("authorization", auth);
        }
        let status = status_of(app.clone(), req.body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "auth header: {auth:?}");
    }
}

async fn connect(
    addr: std::net::SocketAddr,
) -> rmcp::service::RunningService<rmcp::RoleClient, ClientConfig> {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{addr}/mcp"))
            .auth_header(MCP_TOKEN),
    );
    ClientConfig::default().serve(transport).await.unwrap()
}

fn text_of(result: &rmcp::model::CallToolResult) -> String {
    result.content[0]
        .as_text()
        .expect("text content")
        .text
        .clone()
}

#[tokio::test]
async fn get_me_round_trip() {
    let addr = spawn(app(mock_forgejo().await, FORGEJO_TOKEN)).await;
    let client = connect(addr).await;

    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "get_me"));

    let result = client
        .call_tool(CallToolRequestParams::new("get_me"))
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(false));
    let user: serde_json::Value = serde_json::from_str(&text_of(&result)).unwrap();
    assert_eq!(user["login"], "alice");
}

#[tokio::test]
async fn forgejo_errors_become_tool_errors() {
    let addr = spawn(app(mock_forgejo().await, "wrong")).await;
    let client = connect(addr).await;

    let result = client
        .call_tool(CallToolRequestParams::new("get_me"))
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("bad token"));
}
