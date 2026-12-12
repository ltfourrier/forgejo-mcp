//! End-to-end tests of the git proxy: the real `git` client talks to the
//! proxy, which talks to a fake Forgejo serving repositories with the real
//! `git http-backend`.

use std::{
    collections::BTreeSet,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use forgejo_mcp::{auth::Authenticator, config::TokenMap, http};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

const ALICE_CLIENT: &str = "alice-client-token-0123456789abcdef";
const BROKEN_CLIENT: &str = "broken-client-token-0123456789abcd";
/// What the proxy must send to Forgejo for alice: basic auth with her
/// Forgejo token as the password.
const ALICE_UPSTREAM_AUTH: &str = "Basic Zm9yZ2Vqby1tY3A6Zm9yZ2Vqby1hbGljZQ=="; // forgejo-mcp:forgejo-alice

async fn spawn(router: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

#[derive(Clone)]
struct Upstream {
    root: PathBuf,
    /// Authorization headers received.
    seen_auth: Arc<Mutex<Vec<String>>>,
}

/// A fake Forgejo: checks the token, then runs `git http-backend` as a CGI.
async fn cgi(
    State(up): State<Upstream>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    up.seen_auth.lock().unwrap().push(auth.clone());
    if auth != ALICE_UPSTREAM_AUTH {
        return (
            StatusCode::UNAUTHORIZED,
            [("www-authenticate", "Basic realm=\"Forgejo\"")],
        )
            .into_response();
    }

    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let mut child = tokio::process::Command::new("git")
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", &up.root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REMOTE_USER", "alice")
        .env("REMOTE_ADDR", "127.0.0.1")
        .env("REQUEST_METHOD", method.as_str())
        .env("PATH_INFO", uri.path())
        .env("QUERY_STRING", uri.query().unwrap_or_default())
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("HTTP_CONTENT_ENCODING", header("content-encoding"))
        .env("GIT_PROTOCOL", header("git-protocol"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(&body).await.unwrap();
    drop(stdin);
    let output = child.wait_with_output().await.unwrap();

    // CGI output: headers, a blank line, the body.
    let out = output.stdout;
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, i + 4))
        .or_else(|| {
            out.windows(2)
                .position(|w| w == b"\n\n")
                .map(|i| (i, i + 2))
        })
        .expect("CGI headers");
    let head = String::from_utf8_lossy(&out[..split.0]).into_owned();
    let mut response = Response::builder();
    for line in head.lines() {
        let (name, value) = line.split_once(':').unwrap();
        let value = value.trim();
        if name.eq_ignore_ascii_case("status") {
            let code: u16 = value[..3].parse().unwrap();
            response = response.status(code);
        } else {
            response = response.header(name, value);
        }
    }
    response.body(Body::from(out[split.1..].to_vec())).unwrap()
}

async fn git(dir: &Path, home: &Path, args: &[&str]) -> std::process::Output {
    tokio::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .await
        .unwrap()
}

async fn git_ok(dir: &Path, home: &Path, args: &[&str]) -> String {
    let out = git(dir, home, args).await;
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

struct Setup {
    _tmp: tempfile::TempDir,
    work: PathBuf,
    home: PathBuf,
    bare: PathBuf,
    proxy: SocketAddr,
    seen_auth: Arc<Mutex<Vec<String>>>,
}

async fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let root = tmp.path().join("forgejo");
    let work = tmp.path().join("work");
    for dir in [&home, &root, &work] {
        std::fs::create_dir_all(dir).unwrap();
    }

    // acme/app.git with one commit on main.
    let seed = tmp.path().join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git_ok(&seed, &home, &["init", "-q", "-b", "main"]).await;
    std::fs::write(seed.join("README"), "hello\n").unwrap();
    git_ok(&seed, &home, &["add", "README"]).await;
    git_ok(&seed, &home, &["commit", "-q", "-m", "init"]).await;
    std::fs::create_dir_all(root.join("acme")).unwrap();
    let bare = root.join("acme/app.git");
    git_ok(
        tmp.path(),
        &home,
        &[
            "clone",
            "-q",
            "--bare",
            seed.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    )
    .await;

    let seen_auth = Arc::new(Mutex::new(Vec::new()));
    let upstream = spawn(
        Router::new()
            .fallback(cgi)
            .layer(axum::extract::DefaultBodyLimit::disable())
            .with_state(Upstream {
                root,
                seen_auth: seen_auth.clone(),
            }),
    )
    .await;

    let map = TokenMap::parse(&format!(
        r#"
        [[agent]]
        name = "alice"
        client_token = "{ALICE_CLIENT}"
        forgejo_token = "forgejo-alice"

        [[agent]]
        name = "broken"
        client_token = "{BROKEN_CLIENT}"
        forgejo_token = "revoked"
        "#
    ))
    .unwrap();
    let auth = Authenticator::from_token_map(
        &format!("http://{upstream}").parse().unwrap(),
        map,
        &BTreeSet::new(),
    )
    .unwrap();
    let options = http::RouterOptions {
        allowed_hosts: vec!["127.0.0.1".into()],
        ..Default::default()
    };
    let proxy = spawn(http::router(auth, options, CancellationToken::new())).await;

    Setup {
        _tmp: tmp,
        work,
        home,
        bare,
        proxy,
        seen_auth,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn clone_and_push_with_bearer_token() {
    let s = setup().await;
    let url = format!("http://{}/git/acme/app.git", s.proxy);
    let header = format!("http.extraHeader=Authorization: Bearer {ALICE_CLIENT}");
    git_ok(
        &s.work,
        &s.home,
        &["-c", &header, "clone", "-q", &url, "app"],
    )
    .await;
    let app = s.work.join("app");
    assert_eq!(
        std::fs::read_to_string(app.join("README")).unwrap(),
        "hello\n"
    );

    std::fs::write(app.join("NEW"), "change\n").unwrap();
    git_ok(&app, &s.home, &["checkout", "-q", "-b", "agent/change"]).await;
    git_ok(&app, &s.home, &["add", "NEW"]).await;
    git_ok(&app, &s.home, &["commit", "-q", "-m", "change"]).await;
    git_ok(
        &app,
        &s.home,
        &["-c", &header, "push", "-q", "origin", "agent/change"],
    )
    .await;

    let pushed = git_ok(&s.bare, &s.home, &["log", "--format=%s", "agent/change"]).await;
    assert_eq!(pushed.lines().next(), Some("change"));

    // Forgejo only ever saw the server-side token, never the client's.
    let seen = s.seen_auth.lock().unwrap();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|a| a == ALICE_UPSTREAM_AUTH), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn clone_with_token_as_basic_auth_password() {
    let s = setup().await;
    let url = format!("http://agent:{ALICE_CLIENT}@{}/git/acme/app", s.proxy);
    git_ok(&s.work, &s.home, &["clone", "-q", &url, "app"]).await;
    assert!(s.work.join("app/README").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn clone_without_credentials_fails() {
    let s = setup().await;
    let url = format!("http://{}/git/acme/app.git", s.proxy);
    let out = git(&s.work, &s.home, &["clone", "-q", &url, "app"]).await;
    assert!(!out.status.success());
    assert!(
        s.seen_auth.lock().unwrap().is_empty(),
        "Forgejo must not be called"
    );

    let resp = reqwest::get(format!("{url}/info/refs?service=git-upload-pack"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let challenge = resp.headers()["www-authenticate"].to_str().unwrap();
    assert!(challenge.starts_with("Basic"), "{challenge}");
}

async fn get(s: &Setup, path: &str, token: &str) -> reqwest::Response {
    reqwest::Client::new()
        .get(format!("http://{}{path}", s.proxy))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_forgejo_token_is_a_gateway_error() {
    let s = setup().await;
    let resp = get(
        &s,
        "/git/acme/app.git/info/refs?service=git-upload-pack",
        BROKEN_CLIENT,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    assert!(!resp.headers().contains_key("www-authenticate"));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_smart_http_is_proxied() {
    let s = setup().await;
    for (path, expected) in [
        // Dumb protocol.
        ("/git/acme/app.git/info/refs", StatusCode::FORBIDDEN),
        (
            "/git/acme/app.git/info/refs?service=other",
            StatusCode::FORBIDDEN,
        ),
        ("/git/acme/app.git/HEAD", StatusCode::METHOD_NOT_ALLOWED),
        (
            "/git/acme/app.git/objects/info/packs",
            StatusCode::NOT_FOUND,
        ),
        // Path traversal.
        (
            "/git/../app.git/info/refs?service=git-upload-pack",
            StatusCode::NOT_FOUND,
        ),
        (
            "/git/acme/%2E%2E/info/refs?service=git-upload-pack",
            StatusCode::NOT_FOUND,
        ),
        // Invalid repository name.
        (
            "/git/acme/.git/info/refs?service=git-upload-pack",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let resp = get(&s, path, ALICE_CLIENT).await;
        assert_eq!(resp.status(), expected, "{path}");
    }
    assert!(
        s.seen_auth.lock().unwrap().is_empty(),
        "Forgejo must not be called"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn large_push_is_streamed() {
    let s = setup().await;
    let url = format!("http://agent:{ALICE_CLIENT}@{}/git/acme/app.git", s.proxy);
    git_ok(&s.work, &s.home, &["clone", "-q", &url, "app"]).await;
    let app = s.work.join("app");
    // Incompressible and larger than git's 1 MiB http.postBuffer, so git
    // sends the pack with chunked transfer encoding.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let data: Vec<u8> = (0..3 << 20)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect();
    std::fs::write(app.join("blob.bin"), &data).unwrap();
    git_ok(&app, &s.home, &["add", "blob.bin"]).await;
    git_ok(&app, &s.home, &["commit", "-q", "-m", "big"]).await;
    git_ok(
        &app,
        &s.home,
        &["push", "-q", "origin", "HEAD:refs/heads/big"],
    )
    .await;
    let size = git_ok(&s.bare, &s.home, &["cat-file", "-s", "big:blob.bin"]).await;
    assert_eq!(size.trim(), (3 << 20).to_string());
}
