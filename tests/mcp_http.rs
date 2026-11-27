use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::timeout;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn clear_forgejo_env(cmd: &mut Command) {
    for key in [
        "FORGEJO_URL",
        "FORGEJO_TOKEN",
        "FORGEJO_ACCESS_TOKEN",
        "FORGEJO_CONFIG",
        "FORGEJO_TRANSPORT",
        "FORGEJO_HTTP__BIND",
        "FORGEJO_HTTP__PATH",
        "FORGEJO_HTTP__STATELESS",
    ] {
        cmd.env_remove(key);
    }
}

struct HttpChild {
    child: Child,
    origin: String,
    mcp_path: String,
    #[allow(dead_code)]
    stderr_log: std::sync::Arc<std::sync::Mutex<String>>,
}

impl HttpChild {
    async fn start(args: &[&str]) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_forgejo-mcp"));
        clear_forgejo_env(&mut cmd);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn forgejo-mcp");
        let stderr = child.stderr.take().unwrap();
        let mut lines = BufReader::new(stderr);
        let mut line = String::new();
        let parsed = timeout(Duration::from_secs(20), async {
            loop {
                line.clear();
                let n = lines.read_line(&mut line).await.expect("read stderr");
                assert!(n > 0, "server exited before listening: {line}");
                if let Some(pos) = line.find("listening on http://") {
                    let rest = &line[pos + "listening on ".len()..];
                    let url = rest.split_whitespace().next().expect("url after listening on");
                    let path_start = 7 + url[7..].find('/').expect("path in listening url");
                    return (url[..path_start].to_string(), url[path_start..].to_string());
                }
            }
        })
        .await
        .expect("timeout waiting for listening line");
        let (origin, mcp_path) = parsed;
        let stderr_log = std::sync::Arc::new(std::sync::Mutex::new(line));
        let drain_log = stderr_log.clone();
        tokio::spawn(async move {
            let mut line = String::new();
            loop {
                line.clear();
                match lines.read_line(&mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        drain_log.lock().unwrap().push_str(&line);
                    }
                }
            }
        });
        Self {
            child,
            origin,
            mcp_path,
            stderr_log,
        }
    }

    fn mcp_url(&self) -> String {
        format!("{}{}", self.origin, self.mcp_path)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }
}

impl Drop for HttpChild {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

struct RpcResponse {
    status: u16,
    session_id: Option<String>,
    messages: Vec<Value>,
}

async fn post_rpc(
    client: &reqwest::Client,
    url: &str,
    session: Option<&str>,
    msg: Value,
) -> RpcResponse {
    let mut req = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-06-18")
        .body(msg.to_string());
    if let Some(session) = session {
        req = req.header("mcp-session-id", session);
    }
    let resp = timeout(Duration::from_secs(20), req.send())
        .await
        .expect("send rpc")
        .expect("rpc response");
    let status = resp.status().as_u16();
    let session_id = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = resp.text().await.expect("read body");
    let messages: Vec<Value> = if content_type.contains("text/event-stream") {
        body.lines()
            .filter_map(|l| l.strip_prefix("data: "))
            .filter_map(|d| serde_json::from_str(d).ok())
            .collect()
    } else if !body.trim().is_empty() {
        vec![serde_json::from_str(&body).expect("json body")]
    } else {
        vec![]
    };
    RpcResponse {
        status,
        session_id,
        messages,
    }
}

fn rpc(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

async fn handshake(client: &reqwest::Client, mcp_url: &str) -> String {
    let resp = post_rpc(
        client,
        mcp_url,
        None,
        rpc(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test-client", "version": "0.0.1"}
            }),
        ),
    )
    .await;
    assert_eq!(resp.status, 200, "initialize status");
    let session = resp.session_id.expect("mcp-session-id header");
    let init = resp
        .messages
        .iter()
        .find(|m| m.get("id").and_then(|i| i.as_i64()) == Some(1))
        .expect("initialize response");
    assert_eq!(init["result"]["serverInfo"]["name"], "forgejo-mcp");

    let resp = post_rpc(
        client,
        mcp_url,
        Some(&session),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    assert!(
        resp.status == 202 || resp.status == 200,
        "initialized status: {}",
        resp.status
    );
    session
}

#[tokio::test]
async fn http_transport_handshake_lists_45_tools_and_calls_them() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"login": "alice", "id": 1})))
        .mount(&server)
        .await;

    let mcp = HttpChild::start(&[
        "--transport",
        "http",
        "--http-bind",
        "127.0.0.1:0",
        "--url",
        &server.uri(),
        "--token",
        "test-token",
    ])
    .await;
    let mcp_url = mcp.mcp_url();
    let client = reqwest::Client::new();

    let health = timeout(Duration::from_secs(10), client.get(mcp.url("/healthz")).send())
        .await
        .expect("healthz request")
        .expect("healthz response");
    assert_eq!(health.status(), 200);
    assert_eq!(health.text().await.unwrap(), "ok");

    let session = handshake(&client, &mcp_url).await;

    let resp = post_rpc(&client, &mcp_url, Some(&session), rpc(2, "tools/list", json!({}))).await;
    let tools_msg = resp.messages
        .iter()
        .find(|m| m.get("id").and_then(|i| i.as_i64()) == Some(2))
        .expect("tools/list response");
    let tools = tools_msg["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 45, "expected 45 tools, got {}", tools.len());

    let resp = post_rpc(
        &client,
        &mcp_url,
        Some(&session),
        rpc(3, "tools/call", json!({"name": "get_me", "arguments": {}})),
    )
    .await;
    let call = resp.messages
        .iter()
        .find(|m| m.get("id").and_then(|i| i.as_i64()) == Some(3))
        .expect("tools/call response");
    assert_eq!(call["result"]["isError"], Value::Bool(false));
    let text = call["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["login"], "alice");
}

#[tokio::test]
async fn http_transport_works_from_toml_config_file_only() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"login": "bob", "id": 2})))
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("forgejo-mcp.toml");
    std::fs::write(
        &config_path,
        format!(
            "url = \"{}\"\ntoken = \"file-token\"\ntransport = \"http\"\n[http]\nbind = \"127.0.0.1:0\"\n",
            server.uri()
        ),
    )
    .unwrap();

    let config_arg = config_path.to_str().unwrap().to_string();
    let mcp = HttpChild::start(&["--config", &config_arg]).await;
    let mcp_url = mcp.mcp_url();
    let client = reqwest::Client::new();
    let session = handshake(&client, &mcp_url).await;

    let resp = post_rpc(
        &client,
        &mcp_url,
        Some(&session),
        rpc(2, "tools/call", json!({"name": "get_me", "arguments": {}})),
    )
    .await;
    let call = resp.messages
        .iter()
        .find(|m| m.get("id").and_then(|i| i.as_i64()) == Some(2))
        .expect("tools/call response");
    let text = call["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["login"], "bob");

    assert!(Path::new(&config_arg).exists());
}
