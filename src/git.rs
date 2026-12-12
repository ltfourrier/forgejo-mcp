//! Git smart-HTTP proxy, so that clients can clone and push without ever
//! holding a Forgejo token.
//!
//! Routes (under the HTTP transport):
//! - `GET  /git/{owner}/{repo}.git/info/refs?service=git-upload-pack|git-receive-pack`
//! - `POST /git/{owner}/{repo}.git/git-upload-pack` (fetch, clone)
//! - `POST /git/{owner}/{repo}.git/git-receive-pack` (push)
//!
//! Clients authenticate with their MCP client token, either as a bearer token
//! (`http.extraHeader`) or as the password of HTTP basic auth (any user name).
//! The request is then forwarded to Forgejo with the Forgejo token of the
//! client's identity, added here. Bodies are streamed in both directions.
//! Nothing else of Forgejo is reachable through these routes.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::Engine;
use reqwest::Method;
use serde::Deserialize;

use crate::{
    auth::{Authenticator, Identity, Unauthorized},
    forgejo::ApiError,
};

const UPLOAD_PACK: &str = "git-upload-pack";
const RECEIVE_PACK: &str = "git-receive-pack";

/// Request headers passed on to Forgejo.
const FORWARDED_REQUEST_HEADERS: [&str; 5] = [
    "content-type",
    "content-encoding",
    "accept",
    "accept-encoding",
    "git-protocol",
];
/// Response headers passed back to the client.
const FORWARDED_RESPONSE_HEADERS: [&str; 5] = [
    "content-type",
    "content-encoding",
    "cache-control",
    "expires",
    "pragma",
];

pub fn routes(auth: Arc<Authenticator>, allowed_hosts: Arc<Vec<String>>) -> Router {
    Router::new()
        .route("/git/{owner}/{repo}/info/refs", get(info_refs))
        .route("/git/{owner}/{repo}/{service}", post(service))
        .layer(middleware::from_fn_with_state(auth, require_git_auth))
        .layer(middleware::from_fn_with_state(allowed_hosts, check_host))
}

#[derive(Deserialize)]
struct InfoRefsQuery {
    service: Option<String>,
}

async fn info_refs(
    Path((owner, repo)): Path<(String, String)>,
    Query(query): Query<InfoRefsQuery>,
    identity: axum::Extension<Identity>,
    headers: HeaderMap,
) -> Response {
    // Only the smart protocol: the dumb one would expose arbitrary files.
    let service = match query.service.as_deref() {
        Some(s @ (UPLOAD_PACK | RECEIVE_PACK)) => s,
        _ => return (StatusCode::FORBIDDEN, "only smart HTTP is supported").into_response(),
    };
    let rest = format!("info/refs?service={service}");
    forward(
        &identity,
        Method::GET,
        &owner,
        &repo,
        &rest,
        service,
        &headers,
        Body::empty(),
    )
    .await
}

async fn service(
    Path((owner, repo, service)): Path<(String, String, String)>,
    identity: axum::Extension<Identity>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if service != UPLOAD_PACK && service != RECEIVE_PACK {
        return StatusCode::NOT_FOUND.into_response();
    }
    forward(
        &identity,
        Method::POST,
        &owner,
        &repo,
        &service,
        &service,
        &headers,
        body,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn forward(
    identity: &Identity,
    method: Method,
    owner: &str,
    repo: &str,
    rest: &str,
    service: &str,
    headers: &HeaderMap,
    body: Body,
) -> Response {
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    tracing::info!(agent = %identity.name, %owner, %repo, %service, %method, "git request");
    let mut request = match identity.client.git_request(method, owner, repo, rest) {
        Ok(request) => request,
        Err(e @ ApiError::InvalidArgument(_)) => {
            return (StatusCode::BAD_REQUEST, e.to_string()).into_response();
        }
        Err(e) => return (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    };
    for name in FORWARDED_REQUEST_HEADERS {
        if let Some(value) = headers.get(name) {
            request = request.header(name, value);
        }
    }
    let upstream = match request
        .body(reqwest::Body::wrap_stream(body.into_data_stream()))
        .send()
        .await
    {
        Ok(response) => response,
        Err(e) => {
            tracing::warn!(error = %e, "git request to Forgejo failed");
            return (StatusCode::BAD_GATEWAY, "could not reach Forgejo").into_response();
        }
    };

    let status = upstream.status();
    if status == StatusCode::UNAUTHORIZED {
        // The server's Forgejo token for this identity was refused. Do not
        // pass the challenge on: the client's own credentials were fine.
        tracing::warn!(agent = %identity.name, "Forgejo refused the token for git");
        return (
            StatusCode::BAD_GATEWAY,
            "Forgejo refused this server's credentials for your account",
        )
            .into_response();
    }
    let mut response = Response::builder().status(status);
    for name in FORWARDED_RESPONSE_HEADERS {
        if let Some(value) = upstream.headers().get(name) {
            response = response.header(name, value);
        }
    }
    response
        .body(Body::from_stream(upstream.bytes_stream()))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

/// Like the MCP endpoint's check, but also accepting the client token as a
/// basic-auth password, which is what git sends from a credential helper.
async fn require_git_auth(
    State(auth): State<Arc<Authenticator>>,
    mut request: Request,
    next: Next,
) -> Response {
    let token = client_token(request.headers());
    match auth.authenticate(token.as_deref()) {
        Ok(identity) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Err(Unauthorized) => (
            StatusCode::UNAUTHORIZED,
            [(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"forgejo-mcp\", charset=\"UTF-8\""),
            )],
            "unauthorized",
        )
            .into_response(),
    }
}

/// The client token from `Authorization: Bearer <token>` or from the
/// password of `Authorization: Basic ...`.
fn client_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, credentials) = value.split_once(' ')?;
    let credentials = credentials.trim();
    if scheme.eq_ignore_ascii_case("bearer") {
        return Some(credentials.to_owned());
    }
    if scheme.eq_ignore_ascii_case("basic") {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(credentials)
            .ok()?;
        let decoded = String::from_utf8(decoded).ok()?;
        let (_user, password) = decoded.split_once(':')?;
        return Some(password.to_owned());
    }
    None
}

/// DNS-rebinding protection, as on `/mcp`: the `Host` header must be one of
/// the allowed hosts (an entry without a port allows any port).
async fn check_host(
    State(allowed): State<Arc<Vec<String>>>,
    request: Request,
    next: Next,
) -> Response {
    if host_allowed(request.headers().get(header::HOST), &allowed) {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "host not allowed").into_response()
    }
}

fn host_allowed(host: Option<&HeaderValue>, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let parse = |s: &str| {
        let authority: axum::http::uri::Authority = s.trim().parse().ok()?;
        Some((
            authority
                .host()
                .trim_matches(['[', ']'])
                .to_ascii_lowercase(),
            authority.port_u16(),
        ))
    };
    let Some((host, port)) = host.and_then(|h| h.to_str().ok()).and_then(parse) else {
        return false;
    };
    allowed
        .iter()
        .filter_map(|a| parse(a))
        .any(|(h, p)| h == host && p.is_none_or(|p| Some(p) == port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(auth: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, auth.parse().unwrap());
        h
    }

    #[test]
    fn client_token_from_bearer_or_basic() {
        assert_eq!(client_token(&headers("Bearer abc")).as_deref(), Some("abc"));
        // base64("x:secret")
        assert_eq!(
            client_token(&headers("Basic eDpzZWNyZXQ=")).as_deref(),
            Some("secret")
        );
        assert_eq!(client_token(&headers("Basic !!!")), None);
        assert_eq!(client_token(&headers("Digest abc")), None);
        assert_eq!(client_token(&HeaderMap::new()), None);
    }

    #[test]
    fn host_check() {
        let allowed = vec!["mcp.example.com".to_owned(), "127.0.0.1:8080".to_owned()];
        let ok = |h: &str| host_allowed(Some(&h.parse().unwrap()), &allowed);
        assert!(ok("mcp.example.com"));
        assert!(ok("MCP.example.com:443"));
        assert!(ok("127.0.0.1:8080"));
        assert!(!ok("127.0.0.1:9090"));
        assert!(!ok("evil.example"));
        assert!(!host_allowed(None, &allowed));
    }
}
