//! End-to-end tests of the HTTP transport and the tools, against a mock
//! Forgejo API.

use std::{
    collections::BTreeSet,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, Request, StatusCode, Uri},
    routing::get,
};
use forgejo_mcp::{auth::Authenticator, config::TokenMap, http, server::parse_disabled_tools};
use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult, ClientConfig},
    service::RunningService,
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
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

/// Requests with a body received by the mock Forgejo: (path, body).
type Writes = Arc<Mutex<Vec<(String, Value)>>>;

fn login_of(headers: &HeaderMap) -> Option<&'static str> {
    match headers.get("authorization").and_then(|v| v.to_str().ok()) {
        Some("token forgejo-alice") => Some("alice"),
        Some("token forgejo-bob") => Some("bob"),
        _ => None,
    }
}

fn pull(number: u64, title: &str, head: &str) -> Value {
    json!({
        "number": number,
        "title": title,
        "body": "Description",
        "state": "open",
        "draft": title.starts_with("WIP:"),
        "merged": false,
        "mergeable": true,
        "html_url": format!("https://f.example/acme/app/pulls/{number}"),
        "user": { "login": "alice", "id": 1 },
        "head": { "ref": head, "label": head, "sha": "headsha", "repo": { "full_name": "acme/app" } },
        "base": { "ref": "main", "label": "main", "sha": "basesha", "repo": { "full_name": "acme/app" } },
        "additions": 3,
        "ignored_field": "not shown",
    })
}

fn issue(number: u64, title: &str, labels: &[(u64, &str)], is_pull: bool) -> Value {
    json!({
        "number": number,
        "title": title,
        "body": "Steps to reproduce",
        "state": "open",
        "html_url": format!("https://f.example/acme/app/issues/{number}"),
        "user": { "login": "alice" },
        "labels": labels.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "assignees": [{ "login": "bob" }],
        "comments": 1,
        "pull_request": if is_pull { json!({ "merged": false }) } else { Value::Null },
    })
}

fn record(writes: &Writes, uri: &Uri, body: Value) {
    writes.lock().unwrap().push((uri.path().to_owned(), body));
}

/// A fake Forgejo with one repository, `acme/app`, and two accounts.
async fn mock_forgejo(writes: Writes) -> SocketAddr {
    let repo = "/api/v1/repos/acme/app";
    let router = Router::new()
        .route(
            "/api/v1/user",
            get(|headers: HeaderMap| async move {
                match login_of(&headers) {
                    Some(login) => Ok(Json(json!({ "id": 1, "login": login }))),
                    None => Err((
                        StatusCode::UNAUTHORIZED,
                        Json(json!({ "message": "bad token" })),
                    )),
                }
            }),
        )
        .route(
            repo,
            get(|| async {
                Json(json!({
                    "full_name": "acme/app",
                    "owner": { "login": "acme" },
                    "default_branch": "main",
                    "clone_url": "https://f.example/acme/app.git",
                    "default_merge_style": "squash",
                    "allow_merge_commits": false,
                    "allow_squash_merge": true,
                    "allow_rebase": true,
                }))
            }),
        )
        .route(
            &format!("{repo}/pulls"),
            get(|| async {
                // Like Forgejo before v16: the head filter is ignored.
                Json(json!([pull(1, "Other", "other"), null, pull(7, "Mine", "feature")]))
            })
            .post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body.clone());
                    let mut pr = pull(7, body["title"].as_str().unwrap(), body["head"].as_str().unwrap());
                    pr["base"]["ref"] = body["base"].clone();
                    (StatusCode::CREATED, Json(pr))
                },
            ),
        )
        .route(
            &format!("{repo}/pulls/7"),
            get(|| async { Json(pull(7, "WIP: Mine", "feature")) }).patch(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body.clone());
                    let title = body["title"].as_str().unwrap_or("WIP: Mine").to_owned();
                    Json(pull(7, &title, "feature"))
                },
            ),
        )
        .route(
            &format!("{repo}/pulls/7/merge"),
            axum::routing::post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    StatusCode::OK
                },
            ),
        )
        .route(
            &format!("{repo}/issues"),
            get(|uri: Uri| async move {
                let query = uri.query().unwrap_or_default();
                assert!(query.contains("type=issues"), "{query}");
                // A pull request and an issue without the label slip through,
                // as if Forgejo had ignored the filters.
                Json(json!([
                    issue(7, "A pull request", &[(1, "bug")], true),
                    issue(4, "Untagged", &[], false),
                    issue(3, "Crash", &[(1, "bug")], false),
                ]))
            })
            .post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body.clone());
                    (StatusCode::CREATED, Json(issue(5, body["title"].as_str().unwrap(), &[(1, "bug")], false)))
                },
            ),
        )
        .route(
            &format!("{repo}/issues/3"),
            get(|| async { Json(issue(3, "Crash", &[(1, "bug")], false)) }).patch(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    Json(issue(3, "Crash", &[(1, "bug")], false))
                },
            ),
        )
        .route(
            &format!("{repo}/issues/3/labels"),
            axum::routing::put(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    Json(json!([]))
                },
            ),
        )
        .route(
            &format!("{repo}/issues/3/comments"),
            get(|| async {
                Json(json!([{
                    "id": 21, "body": "Same here", "user": { "login": "bob" },
                    "created_at": "2026-12-12T10:00:00Z",
                }]))
            })
            .post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    (
                        StatusCode::CREATED,
                        Json(json!({ "id": 22, "user": { "login": "alice" } })),
                    )
                },
            ),
        )
        .route(
            &format!("{repo}/issues/7"),
            get(|| async { Json(issue(7, "Mine", &[], true)) }),
        )
        .route(
            &format!("{repo}/labels"),
            get(|| async {
                Json(json!([{ "id": 1, "name": "bug" }, { "id": 2, "name": "docs" }]))
            }),
        )
        .route(
            "/api/v1/orgs/acme/labels",
            get(|| async { Json(json!([{ "id": 9, "name": "org-wide" }])) }),
        )
        .route(
            &format!("{repo}/issues/7/comments"),
            get(|| async {
                Json(json!([{
                    "id": 11, "body": "Looks good overall", "user": { "login": "laurent" },
                    "created_at": "2026-12-12T10:00:00Z",
                }]))
            })
            .post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    (
                        StatusCode::CREATED,
                        Json(json!({ "id": 12, "user": { "login": "alice" } })),
                    )
                },
            ),
        )
        .route(
            &format!("{repo}/pulls/7/reviews"),
            get(|| async {
                Json(json!([
                    { "id": 3, "state": "REQUEST_CHANGES", "body": "Please fix", "comments_count": 1, "user": { "login": "laurent" } },
                    { "id": 4, "state": "REQUEST_REVIEW", "body": "", "comments_count": 0, "user": { "login": "laurent" } },
                ]))
            })
            .post(
                |State(w): State<Writes>, uri: Uri, Json(body): Json<Value>| async move {
                    record(&w, &uri, body);
                    Json(json!({
                        "id": 5, "state": "COMMENT", "user": { "login": "alice" },
                        "html_url": "https://f.example/acme/app/pulls/7#issuecomment-30",
                    }))
                },
            ),
        )
        .route(
            &format!("{repo}/pulls/7/reviews/3/comments"),
            get(|| async {
                Json(json!([{
                    "id": 9, "path": "src/lib.rs", "body": "typo", "position": 12,
                    "original_position": 0, "diff_hunk": "@@ -1 +1 @@", "resolver": null,
                    "user": { "login": "laurent" },
                }]))
            }),
        )
        .route(
            &format!("{repo}/commits/{{git_ref}}/status"),
            get(|Path(git_ref): Path<String>| async move {
                Json(json!({
                    "sha": git_ref,
                    "state": "failure",
                    "total_count": 1,
                    "statuses": [{
                        "context": "CI / test", "status": "failure", "description": "Failed",
                        "target_url": "https://f.example/acme/app/actions/runs/5/jobs/0",
                    }],
                }))
            }),
        )
        .route(
            &format!("{repo}/actions/runs"),
            get(|uri: Uri| async move {
                assert_eq!(uri.query(), Some("page=1&limit=20&head_sha=headsha"));
                Json(json!({ "total_count": 1, "workflow_runs": [{
                    "id": 42, "index_in_repo": 5, "workflow_id": "ci.yml", "status": "failure",
                    "commit_sha": "headsha", "prettyref": "feature", "event_payload": "{...}",
                }]}))
            }),
        )
        .route(
            &format!("{repo}/actions/runs/42/jobs"),
            get(|| async {
                Json(json!([
                    { "id": 100, "name": "test", "status": "failure", "attempt": 1 },
                    { "id": 101, "name": "lint", "status": "success", "attempt": 1 },
                ]))
            }),
        )
        .route(
            &format!("{repo}/actions/jobs/100/logs"),
            get(|| async {
                (0..300)
                    .map(|i| format!("line {i}\n"))
                    .collect::<String>()
            }),
        )
        .with_state(writes);
    spawn(router).await
}

struct Setup {
    addr: SocketAddr,
    writes: Writes,
}

/// alice: everything but the globally disabled tools; bob: also no comments.
async fn app_with(globally_disabled: &[&str]) -> (Router, Writes) {
    let writes = Writes::default();
    let forgejo = mock_forgejo(writes.clone()).await;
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
        disabled_tools = ["create_pull_request_comment"]

        [[agent]]
        name = "broken"
        client_token = "{BROKEN_CLIENT}"
        forgejo_token = "revoked"
        "#
    ))
    .unwrap();
    let disabled: BTreeSet<String> = parse_disabled_tools(globally_disabled).unwrap();
    let auth = Authenticator::from_token_map(
        &format!("http://{forgejo}").parse().unwrap(),
        map,
        &disabled,
    )
    .unwrap();
    let options = http::RouterOptions {
        globally_disabled: disabled,
        allowed_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        public_url: Some("https://mcp.example.com/".parse().unwrap()),
    };
    let router = http::router(auth, options, CancellationToken::new());
    (router, writes)
}

async fn setup() -> Setup {
    let (router, writes) = app_with(&[]).await;
    Setup {
        addr: spawn(router).await,
        writes,
    }
}

#[tokio::test]
async fn healthz_needs_no_auth() {
    let req = Request::get("/healthz").body(Body::empty()).unwrap();
    let status = app_with(&[]).await.0.oneshot(req).await.unwrap().status();
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn mcp_rejects_missing_or_wrong_token() {
    let app = app_with(&[]).await.0;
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

async fn connect(addr: SocketAddr, client_token: &str) -> RunningService<RoleClient, ClientConfig> {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{addr}/mcp"))
            .auth_header(client_token),
    );
    ClientConfig::default().serve(transport).await.unwrap()
}

async fn tool_names(client: &RunningService<RoleClient, ClientConfig>) -> Vec<String> {
    let tools = client.list_all_tools().await.unwrap();
    tools.into_iter().map(|t| t.name.into_owned()).collect()
}

async fn call(
    client: &RunningService<RoleClient, ClientConfig>,
    name: &'static str,
    args: Value,
) -> CallToolResult {
    let Value::Object(args) = args else {
        panic!("arguments must be an object")
    };
    client
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .unwrap()
}

fn text_of(result: &CallToolResult) -> &str {
    &result.content[0].as_text().expect("text content").text
}

/// The JSON of a successful tool result.
fn ok_json(result: &CallToolResult) -> Value {
    assert_eq!(result.is_error, Some(false), "{}", text_of(result));
    serde_json::from_str(text_of(result)).unwrap()
}

#[tokio::test]
async fn each_client_token_acts_as_its_own_account() {
    let s = setup().await;
    for (token, login) in [(ALICE_CLIENT, "alice"), (BOB_CLIENT, "bob")] {
        let client = connect(s.addr, token).await;
        let user = ok_json(&call(&client, "get_me", json!({})).await);
        assert_eq!(user["login"], login);
    }
}

#[tokio::test]
async fn forgejo_errors_become_tool_errors() {
    let s = setup().await;
    let client = connect(s.addr, BROKEN_CLIENT).await;
    let result = call(&client, "get_me", json!({})).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("bad token"));
}

#[tokio::test]
async fn every_tool_is_enabled_by_default() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let names = tool_names(&client).await;
    assert_eq!(names.len(), 18, "{names:?}");
    assert!(names.contains(&"merge_pull_request".to_owned()));
}

#[tokio::test]
async fn globally_disabled_tools_are_gone_for_everyone() {
    let (router, writes) = app_with(&["merge_pull_request"]).await;
    let addr = spawn(router).await;
    for token in [ALICE_CLIENT, BOB_CLIENT] {
        let client = connect(addr, token).await;
        assert!(
            !tool_names(&client)
                .await
                .contains(&"merge_pull_request".to_owned())
        );
        // Calling it by name anyway is refused, as for a tool that does not exist.
        let err = client
            .call_tool(
                CallToolRequestParams::new("merge_pull_request").with_arguments(
                    json!({ "owner": "acme", "repo": "app", "number": 7 })
                        .as_object()
                        .unwrap()
                        .clone(),
                ),
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("tool not found"), "{err}");
    }
    assert!(
        writes.lock().unwrap().is_empty(),
        "Forgejo must not be called"
    );
}

#[tokio::test]
async fn per_agent_disabled_tools_apply_to_that_agent_only() {
    let s = setup().await;
    let args = json!({ "owner": "acme", "repo": "app", "number": 7, "body": "hi" });

    let bob = connect(s.addr, BOB_CLIENT).await;
    let names = tool_names(&bob).await;
    assert!(!names.contains(&"create_pull_request_comment".to_owned()));
    assert!(names.contains(&"get_me".to_owned()));
    let err = bob
        .call_tool(
            CallToolRequestParams::new("create_pull_request_comment")
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("tool not found"), "{err}");
    assert!(
        s.writes.lock().unwrap().is_empty(),
        "Forgejo must not be called"
    );

    let alice = connect(s.addr, ALICE_CLIENT).await;
    assert!(
        tool_names(&alice)
            .await
            .contains(&"create_pull_request_comment".to_owned())
    );
    let comment = ok_json(&call(&alice, "create_pull_request_comment", args).await);
    assert_eq!(comment["id"], 12);
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/issues/7/comments");
    assert_eq!(writes[0].1, json!({ "body": "hi" }));
}

#[tokio::test]
async fn get_repo_summarizes() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let repo = ok_json(
        &call(
            &client,
            "get_repo",
            json!({ "owner": "acme", "repo": "app" }),
        )
        .await,
    );
    assert_eq!(repo["default_branch"], "main");
    assert_eq!(repo["owner"], "acme");
    assert_eq!(repo["clone_url"], "https://f.example/acme/app.git");
    assert_eq!(repo["allowed_merge_styles"], json!(["rebase", "squash"]));
    assert_eq!(
        repo["proxy_clone_url"],
        "https://mcp.example.com/git/acme/app.git"
    );
}

#[tokio::test]
async fn create_draft_pull_request_on_default_branch() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "head": "feature", "title": "Add x", "draft": true });
    let pr = ok_json(&call(&client, "create_pull_request", args).await);
    assert_eq!(pr["number"], 7);
    assert_eq!(pr["draft"], true);
    assert_eq!(pr["head"]["sha"], "headsha");
    assert!(pr.get("ignored_field").is_none());
    let writes = s.writes.lock().unwrap();
    assert_eq!(
        writes[0].1,
        json!({ "head": "feature", "base": "main", "title": "WIP: Add x", "body": "" })
    );
}

#[tokio::test]
async fn list_pull_requests_filters_by_head() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "head": "feature" });
    let prs = ok_json(&call(&client, "list_pull_requests", args).await);
    let numbers: Vec<_> = prs
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["number"])
        .collect();
    assert_eq!(numbers, [7]);
    assert!(prs[0].get("body").is_none(), "lists leave out descriptions");
}

#[tokio::test]
async fn mark_ready_for_review_strips_the_draft_prefix() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "number": 7, "draft": false });
    let pr = ok_json(&call(&client, "update_pull_request", args).await);
    assert_eq!(pr["title"], "Mine");
    assert_eq!(pr["draft"], false);
    assert_eq!(s.writes.lock().unwrap()[0].1, json!({ "title": "Mine" }));

    let empty = call(
        &client,
        "update_pull_request",
        json!({ "owner": "acme", "repo": "app", "number": 7 }),
    )
    .await;
    assert_eq!(empty.is_error, Some(true));
}

#[tokio::test]
async fn merge_uses_default_style_and_never_forces() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "number": 7, "head_sha": "headsha" });
    let pr = ok_json(&call(&client, "merge_pull_request", args).await);
    assert_eq!(pr["merge_style"], "squash");
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/pulls/7/merge");
    assert_eq!(
        writes[0].1,
        json!({ "Do": "squash", "head_commit_id": "headsha" })
    );
}

#[tokio::test]
async fn comments_include_inline_review_comments() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "number": 7 });
    let out = ok_json(&call(&client, "list_pull_request_comments", args).await);
    assert_eq!(out["conversation"][0]["body"], "Looks good overall");
    assert_eq!(out["conversation"][0]["author"], "laurent");
    let reviews = out["reviews"].as_array().unwrap();
    assert_eq!(reviews.len(), 1, "pending review requests are left out");
    assert_eq!(reviews[0]["state"], "REQUEST_CHANGES");
    let inline = &reviews[0]["comments"][0];
    assert_eq!(inline["path"], "src/lib.rs");
    assert_eq!(inline["line"], 12);
    assert_eq!(inline["resolved"], false);
}

#[tokio::test]
async fn reply_to_inline_review_comment_lands_on_its_line() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args =
        json!({ "owner": "acme", "repo": "app", "number": 7, "body": "Fixed", "reply_to": 9 });
    let out = ok_json(&call(&client, "create_pull_request_comment", args).await);
    assert_eq!(out["review_id"], 5);
    assert_eq!(out["in_reply_to"], 9);
    assert_eq!(out["path"], "src/lib.rs");
    assert_eq!(out["line"], 12);
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/pulls/7/reviews");
    assert_eq!(
        writes[0].1,
        json!({
            "event": "COMMENT",
            "body": "",
            "comments": [{ "path": "src/lib.rs", "body": "Fixed", "new_position": 12, "old_position": 0 }],
        })
    );
}

#[tokio::test]
async fn reply_to_unknown_review_comment_is_refused() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    // 11 is a conversation comment, not an inline one.
    let args =
        json!({ "owner": "acme", "repo": "app", "number": 7, "body": "Fixed", "reply_to": 11 });
    let result = call(&client, "create_pull_request_comment", args).await;
    assert_eq!(result.is_error, Some(true));
    assert!(
        text_of(&result).contains("no inline review comment 11"),
        "{}",
        text_of(&result)
    );
    assert!(s.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn commit_status_by_branch_name_with_slash() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "ref": "feature/x" });
    let status = ok_json(&call(&client, "get_commit_status", args).await);
    // The ref reached Forgejo as one path segment.
    assert_eq!(status["sha"], "feature/x");
    assert_eq!(status["state"], "failure");
    assert_eq!(status["statuses"][0]["context"], "CI / test");
    assert_eq!(status["statuses"][0]["state"], "failure");
}

#[tokio::test]
async fn ci_logs_of_failed_jobs() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let runs = ok_json(
        &call(
            &client,
            "list_action_runs",
            json!({ "owner": "acme", "repo": "app", "commit_sha": "headsha" }),
        )
        .await,
    );
    let run = &runs["runs"][0];
    assert_eq!(run["id"], 42);
    assert_eq!(run["run_number"], 5);
    assert_eq!(run["workflow"], "ci.yml");
    assert!(run.get("event_payload").is_none());

    let args = json!({ "owner": "acme", "repo": "app", "run_id": 42, "tail_lines": 3 });
    let out = ok_json(&call(&client, "get_action_run_logs", args).await);
    assert_eq!(out["jobs"].as_array().unwrap().len(), 2);
    let logs = out["logs"].as_array().unwrap();
    assert_eq!(logs.len(), 1, "only the failed job");
    assert_eq!(logs[0]["name"], "test");
    assert_eq!(logs[0]["log"], "line 297\nline 298\nline 299");
    assert_eq!(logs[0]["total_lines"], 300);
    assert_eq!(logs[0]["truncated"], true);

    let missing = call(
        &client,
        "get_action_run_logs",
        json!({ "owner": "acme", "repo": "app", "run_id": 7 }),
    )
    .await;
    assert_eq!(missing.is_error, Some(true));
    assert!(text_of(&missing).contains("Forgejo 16"));
}

#[tokio::test]
async fn path_traversal_is_refused() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let result = call(&client, "get_repo", json!({ "owner": "..", "repo": "app" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("invalid argument"));
}

#[tokio::test]
async fn list_issues_leaves_out_pull_requests() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "labels": ["bug"] });
    let out = ok_json(&call(&client, "list_issues", args).await);
    let numbers: Vec<_> = out
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["number"].clone())
        .collect();
    assert_eq!(numbers, [json!(3)]);
    assert_eq!(out[0]["labels"], json!(["bug"]));
    assert_eq!(out[0]["assignees"], json!(["bob"]));
    assert!(out[0].get("body").is_none());
}

#[tokio::test]
async fn create_issue_with_label_names() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({
        "owner": "acme", "repo": "app", "title": "Crash on start",
        "labels": ["bug", "org-wide"], "assignees": ["bob"],
    });
    let out = ok_json(&call(&client, "create_issue", args).await);
    assert_eq!(out["number"], 5);
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/issues");
    assert_eq!(
        writes[0].1,
        json!({ "title": "Crash on start", "body": "", "labels": [1, 9], "assignees": ["bob"] })
    );
}

#[tokio::test]
async fn unknown_labels_change_nothing() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    for (tool, args) in [
        (
            "create_issue",
            json!({ "owner": "acme", "repo": "app", "title": "T", "labels": ["bgu"] }),
        ),
        (
            "update_issue",
            json!({ "owner": "acme", "repo": "app", "number": 3, "state": "closed", "labels": ["bgu"] }),
        ),
    ] {
        let result = call(&client, tool, args).await;
        assert_eq!(result.is_error, Some(true));
        assert!(
            text_of(&result).contains("unknown labels: bgu"),
            "{}",
            text_of(&result)
        );
    }
    assert!(s.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn update_issue_closes_and_replaces_labels() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({
        "owner": "acme", "repo": "app", "number": 3,
        "state": "closed", "labels": ["docs"], "assignees": [],
    });
    ok_json(&call(&client, "update_issue", args).await);
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/issues/3");
    assert_eq!(writes[0].1, json!({ "state": "closed", "assignees": [] }));
    assert_eq!(writes[1].0, "/api/v1/repos/acme/app/issues/3/labels");
    assert_eq!(writes[1].1, json!({ "labels": [2] }));
}

#[tokio::test]
async fn issue_comments() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    let args = json!({ "owner": "acme", "repo": "app", "number": 3 });
    let out = ok_json(&call(&client, "list_issue_comments", args).await);
    assert_eq!(out[0]["body"], "Same here");
    assert_eq!(out[0]["author"], "bob");
    let args = json!({ "owner": "acme", "repo": "app", "number": 3, "body": "Fixed" });
    assert_eq!(
        ok_json(&call(&client, "create_issue_comment", args).await)["id"],
        22
    );
    let writes = s.writes.lock().unwrap();
    assert_eq!(writes[0].0, "/api/v1/repos/acme/app/issues/3/comments");
    assert_eq!(writes[0].1, json!({ "body": "Fixed" }));
}

/// Disabling the pull request tools must not leave the issue tools as a way
/// around it, nor the other way round.
#[tokio::test]
async fn issue_and_pull_request_tools_stay_apart() {
    let s = setup().await;
    let client = connect(s.addr, ALICE_CLIENT).await;
    for (tool, number, expected) in [
        ("get_issue", 7, "#7 is a pull request"),
        ("update_issue", 7, "#7 is a pull request"),
        ("list_issue_comments", 7, "#7 is a pull request"),
        ("create_issue_comment", 7, "#7 is a pull request"),
        ("create_pull_request_comment", 3, "#3 is an issue"),
    ] {
        let args =
            json!({ "owner": "acme", "repo": "app", "number": number, "body": "x", "title": "x" });
        let result = call(&client, tool, args).await;
        assert_eq!(result.is_error, Some(true), "{tool}");
        assert!(
            text_of(&result).contains(expected),
            "{tool}: {}",
            text_of(&result)
        );
    }
    assert!(s.writes.lock().unwrap().is_empty());
}
