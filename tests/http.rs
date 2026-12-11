//! End-to-end tests of the HTTP transport against a mock Forgejo API.

use std::net::SocketAddr;

use axum::{
    Json, Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
    routing::get,
};
use forgejo_mcp::{auth::Authenticator, config::TokenMap, http};
use rmcp::{
    ServiceExt,
    model::{CallToolRequestParams, ClientConfig},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

const ALICE_CLIENT: &str = "alice-client-token-0123456789abcdef";
const BOB_CLIENT: &str = "bob-client-token-0123456789abcdefgh";
const BROKEN_CLIENT: &str = "broken-client-token-0123456789abcd";

/// Serves `router` on an ephemeral loopback port and returns its address.
async fn spawn(router: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

/// A fake Forgejo whose `GET /api/v1/user` knows two accounts.
async fn mock_forgejo() -> SocketAddr {
    spawn(Router::new().route(
        "/api/v1/user",
        get(|headers: HeaderMap| async move {
            let login = match headers.get("authorization").and_then(|v| v.to_str().ok()) {
                Some("token forgejo-alice") => "alice",
                Some("token forgejo-bob") => "bob",
                _ => {
                    let body = Json(serde_json::json!({ "message": "bad token" }));
                    return Err((StatusCode::UNAUTHORIZED, body));
                }
            };
            Ok(Json(serde_json::json!({ "id": 1, "login": login })))
        }),
    ))
    .await
}

async fn app() -> Router {
    let forgejo = mock_forgejo().await;
    let map = TokenMap::parse(&format!(
        r#"
        [[agent]]
        name = "alice"
        client_token = "{ALICE_CLIENT}"
        forgejo_token = "forgejo-alice"

        [[agent]]
        name = "bob"
        client_token = "{BOB_CLIENT}"
        forgejo_token = "forgejo-bob"

        [[agent]]
        name = "broken"
        client_token = "{BROKEN_CLIENT}"
        forgejo_token = "revoked"
        "#
    ))
    .unwrap();
    let auth =
        Authenticator::from_token_map(&format!("http://{forgejo}").parse().unwrap(), map).unwrap();
    http::router(
        auth,
        vec!["127.0.0.1".into(), "localhost".into()],
        CancellationToken::new(),
    )
}

#[tokio::test]
async fn healthz_needs_no_auth() {
    let req = Request::get("/healthz").body(Body::empty()).unwrap();
    let status = app().await.oneshot(req).await.unwrap().status();
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn mcp_rejects_missing_or_wrong_token() {
    let app = app().await;
    let basic = format!("Basic {ALICE_CLIENT}");
    // A Forgejo token is not a valid client token.
    for auth in [
        None,
        Some("Bearer nope"),
        Some("Bearer forgejo-alice"),
        Some(&*basic),
    ] {
        let mut req = Request::post("/mcp").header("host", "localhost");
        if let Some(auth) = auth {
            req = req.header("authorization", auth);
        }
        let req = req.body(Body::empty()).unwrap();
        let status = app.clone().oneshot(req).await.unwrap().status();
        assert_eq!(status, StatusCode::UNAUTHORIZED, "auth header: {auth:?}");
    }
}

async fn call_get_me(addr: SocketAddr, client_token: &str) -> rmcp::model::CallToolResult {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{addr}/mcp"))
            .auth_header(client_token),
    );
    let client = ClientConfig::default().serve(transport).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "get_me"));
    client
        .call_tool(CallToolRequestParams::new("get_me"))
        .await
        .unwrap()
}

fn text_of(result: &rmcp::model::CallToolResult) -> &str {
    &result.content[0].as_text().expect("text content").text
}

#[tokio::test]
async fn each_client_token_acts_as_its_own_account() {
    let addr = spawn(app().await).await;
    for (token, login) in [(ALICE_CLIENT, "alice"), (BOB_CLIENT, "bob")] {
        let result = call_get_me(addr, token).await;
        assert_eq!(result.is_error, Some(false));
        let user: serde_json::Value = serde_json::from_str(text_of(&result)).unwrap();
        assert_eq!(user["login"], login);
    }
}

#[tokio::test]
async fn forgejo_errors_become_tool_errors() {
    let addr = spawn(app().await).await;
    let result = call_get_me(addr, BROKEN_CLIENT).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("bad token"));
}
