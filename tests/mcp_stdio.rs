use serde_json::{Value, json};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::{Duration, timeout};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct McpChild {
    child: Child,
    lines: BufReader<tokio::process::ChildStdout>,
    stdin: tokio::process::ChildStdin,
}

impl McpChild {
    async fn start(url: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_forgejo-mcp"))
            .arg("--url")
            .arg(url)
            .arg("--token")
            .arg("test-token")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn forgejo-mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        Self {
            child,
            lines: BufReader::new(stdout),
            stdin,
        }
    }

    async fn send(&mut self, msg: Value) {
        let mut line = serde_json::to_string(&msg).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    async fn recv(&mut self) -> Value {
        let mut line = String::new();
        timeout(Duration::from_secs(20), self.lines.read_line(&mut line))
            .await
            .expect("timeout waiting for server message")
            .expect("read line");
        assert!(!line.trim().is_empty(), "empty line from server");
        serde_json::from_str(&line).expect("valid JSON-RPC message")
    }

    async fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await;
        loop {
            let msg = self.recv().await;
            if msg.get("id").and_then(|i| i.as_i64()) == Some(id) {
                return msg;
            }
        }
    }
}

#[tokio::test]
async fn stdio_handshake_lists_45_tools_and_calls_them() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"login": "alice", "id": 1})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/issues/5"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"number": 5, "title": "bug", "state": "open"})),
        )
        .mount(&server)
        .await;

    let mut mcp = McpChild::start(&server.uri()).await;

    let init = mcp
        .request(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test-client", "version": "0.0.1"}
            }),
        )
        .await;
    assert!(init.get("result").is_some(), "initialize failed: {init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "forgejo-mcp");

    mcp.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .await;

    let tools = mcp.request(2, "tools/list", json!({})).await;
    let tool_list = tools["result"]["tools"].as_array().expect("tools array");
    let names: Vec<&str> = tool_list
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(tool_list.len(), 45, "expected 45 tools, got: {names:?}");
    for expected in [
        "get_me",
        "issue_read",
        "issue_write",
        "list_issues",
        "add_issue_comment",
        "update_issue_comment",
        "pull_request_read",
        "list_pull_requests",
        "create_pull_request",
        "update_pull_request",
        "merge_pull_request",
        "update_pull_request_branch",
        "pull_request_review_write",
        "add_reply_to_pull_request_comment",
        "add_comment_to_pending_review",
        "request_copilot_review",
        "create_or_update_file",
        "push_files",
        "delete_file",
        "get_file_contents",
        "create_branch",
        "list_branches",
        "list_tags",
        "get_tag",
        "get_commit",
        "list_commits",
        "create_repository",
        "fork_repository",
        "list_repository_collaborators",
        "get_label",
        "list_issue_types",
        "list_issue_fields",
        "sub_issue_write",
        "get_teams",
        "get_team_members",
        "get_latest_release",
        "list_releases",
        "get_release_by_tag",
        "search_repositories",
        "search_users",
        "search_issues",
        "search_pull_requests",
        "search_commits",
        "search_code",
        "run_secret_scanning",
    ] {
        assert!(
            names.contains(&expected),
            "missing tool {expected} in {names:?}"
        );
    }
    let issue_read = tool_list
        .iter()
        .find(|t| t["name"] == "issue_read")
        .unwrap();
    let schema = &issue_read["inputSchema"];
    let required = schema["required"].as_array().unwrap();
    let required: Vec<&str> = required.iter().filter_map(|v| v.as_str()).collect();
    assert!(
        required.contains(&"method")
            && required.contains(&"owner")
            && required.contains(&"repo")
            && required.contains(&"issue_number")
    );
    let method_prop = &schema["properties"]["method"];
    let method_enum: Vec<&str> = method_prop["enum"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(
        method_enum,
        vec![
            "get",
            "get_comments",
            "get_sub_issues",
            "get_parent",
            "get_labels"
        ]
    );

    let res = mcp
        .request(3, "tools/call", json!({"name": "get_me", "arguments": {}}))
        .await;
    let result = &res["result"];
    assert_eq!(result["isError"], Value::Bool(false));
    let text = result["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["login"], "alice");

    let res = mcp
        .request(
            4,
            "tools/call",
            json!({
                "name": "issue_read",
                "arguments": {"method": "get", "owner": "acme", "repo": "infra", "issue_number": 5}
            }),
        )
        .await;
    let text = res["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["title"], "bug");

    let res = mcp
        .request(
            5,
            "tools/call",
            json!({
                "name": "search_code",
                "arguments": {"query": "foo repo:acme/infra"}
            }),
        )
        .await;
    let result = &res["result"];
    assert_eq!(result["isError"], Value::Bool(true));
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Not supported by Forgejo"), "{text}");

    let res = mcp
        .request(
            6,
            "tools/call",
            json!({
                "name": "run_secret_scanning",
                "arguments": {"files": "token = \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\"", "owner": "a", "repo": "b"}
            }),
        )
        .await;
    let text = res["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["findings"][0]["pattern"], "github-token");

    let res = mcp
        .request(
            7,
            "tools/call",
            json!({
                "name": "issue_read",
                "arguments": {"method": "bogus", "owner": "a", "repo": "b", "issue_number": 1}
            }),
        )
        .await;
    assert!(
        res.get("error").is_some() || res["result"]["isError"] == true,
        "invalid enum value must be rejected: {res}"
    );

    mcp.child.kill().await.ok();
}
