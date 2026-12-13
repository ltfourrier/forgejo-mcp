//! Minimal Forgejo REST API client (`/api/v1`).

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Method, RequestBuilder, StatusCode, header};
use serde::{Serialize, de::DeserializeOwned};
use url::Url;

/// Errors returned by the Forgejo client.
#[derive(Debug)]
pub enum ApiError {
    /// Transport-level failure (DNS, connection, timeout, invalid body).
    Http(reqwest::Error),
    /// Forgejo answered with a non-success status.
    Status { status: StatusCode, message: String },
    /// A tool argument cannot be turned into a request (e.g. an empty owner).
    InvalidArgument(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Http(e) => write!(f, "request to Forgejo failed: {e}"),
            ApiError::Status { status, message } => {
                write!(f, "Forgejo returned {status}: {message}")
            }
            ApiError::InvalidArgument(message) => write!(f, "invalid argument: {message}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<reqwest::Error> for ApiError {
    fn from(e: reqwest::Error) -> Self {
        ApiError::Http(e)
    }
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    /// For git traffic: no overall timeout, since clones and pushes of large
    /// repositories legitimately take minutes.
    git_http: reqwest::Client,
    api_base: Url,
    web_base: Url,
    token: String,
}

const USER_AGENT: &str = concat!("forgejo-mcp/", env!("CARGO_PKG_VERSION"));

impl Client {
    pub fn new(base_url: &Url, token: &str) -> anyhow::Result<Self> {
        use std::time::Duration;
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build()?;
        let git_http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(300))
            .build()?;
        Ok(Self {
            http,
            git_http,
            api_base: api_base(base_url),
            web_base: web_base(base_url),
            token: token.to_owned(),
        })
    }

    /// Same instance and connection pools, different account.
    pub fn with_token(&self, token: &str) -> Self {
        Self {
            token: token.to_owned(),
            ..self.clone()
        }
    }

    /// Builds an authenticated request to the smart-HTTP git endpoint
    /// `{owner}/{repo}.git/{rest}` of this account. `rest` must be trusted.
    pub fn git_request(
        &self,
        method: Method,
        owner: &str,
        repo: &str,
        rest: &str,
    ) -> Result<RequestBuilder, ApiError> {
        let path = format!("{}/{}.git/{rest}", segment(owner)?, segment(repo)?);
        let url = self
            .web_base
            .join(&path)
            .map_err(|e| ApiError::InvalidArgument(e.to_string()))?;
        // Forgejo accepts an access token as the basic-auth password.
        Ok(self
            .git_http
            .request(method, url)
            .basic_auth("forgejo-mcp", Some(&self.token)))
    }

    /// Builds an authenticated request for a path relative to `/api/v1/`.
    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = self
            .api_base
            .join(path.trim_start_matches('/'))
            .expect("API paths are valid relative URLs");
        self.http
            .request(method, url)
            .header(header::AUTHORIZATION, format!("token {}", self.token))
            .header(header::ACCEPT, "application/json")
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        json(self.request(Method::GET, path)).await
    }

    pub async fn get_query<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<T, ApiError> {
        json(self.request(Method::GET, path).query(query)).await
    }

    /// GET returning a plain-text body (e.g. Actions job logs).
    pub async fn get_text(&self, path: &str) -> Result<String, ApiError> {
        Ok(checked(self.request(Method::GET, path))
            .await?
            .text()
            .await?)
    }

    pub async fn post<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        json(self.request(Method::POST, path).json(body)).await
    }

    pub async fn put<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        json(self.request(Method::PUT, path).json(body)).await
    }

    pub async fn patch<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        json(self.request(Method::PATCH, path).json(body)).await
    }
}

/// Sends `request` and decodes a JSON body. An empty body decodes as `null`.
async fn json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ApiError> {
    let bytes = checked(request).await?.bytes().await?;
    let bytes: &[u8] = if bytes.is_empty() { b"null" } else { &bytes };
    serde_json::from_slice(bytes).map_err(|e| ApiError::Status {
        status: StatusCode::BAD_GATEWAY,
        message: format!("unexpected response from Forgejo: {e}"),
    })
}

/// Sends `request`, turning a non-success status into [`ApiError::Status`].
async fn checked(request: RequestBuilder) -> Result<reqwest::Response, ApiError> {
    let response = request.send().await?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
        .unwrap_or(body);
    Err(ApiError::Status { status, message })
}

/// Characters left as they are in a path segment (RFC 3986 "unreserved").
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Encodes a caller-supplied value as exactly one path segment.
///
/// `/` is percent-encoded and `.`/`..` are refused, so a value such as
/// `../../admin` can never reach an endpoint other than the one intended.
pub fn segment(value: &str) -> Result<String, ApiError> {
    if value.is_empty() || value == "." || value == ".." {
        return Err(ApiError::InvalidArgument(format!(
            "{value:?} is not a valid path component"
        )));
    }
    Ok(utf8_percent_encode(value, SEGMENT).to_string())
}

/// `repos/{owner}/{repo}/{rest}` with `owner` and `repo` encoded as segments.
/// `rest` must be built from trusted text and [`segment`]-encoded values.
pub fn repo_path(owner: &str, repo: &str, rest: &str) -> Result<String, ApiError> {
    let base = format!("repos/{}/{}", segment(owner)?, segment(repo)?);
    Ok(if rest.is_empty() {
        base
    } else {
        format!("{base}/{rest}")
    })
}

/// `https://host/sub?x` -> `https://host/sub/`
fn web_base(base: &Url) -> Url {
    let mut url = base.clone();
    url.set_query(None);
    url.set_fragment(None);
    let path = format!("{}/", url.path().trim_end_matches('/'));
    url.set_path(&path);
    url
}

/// `https://host/sub` -> `https://host/sub/api/v1/`
fn api_base(base: &Url) -> Url {
    let mut url = base.clone();
    url.set_query(None);
    url.set_fragment(None);
    let path = format!("{}/api/v1/", url.path().trim_end_matches('/'));
    url.set_path(&path);
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_base_handles_subpaths_and_slashes() {
        for (input, expected) in [
            ("https://f.example", "https://f.example/api/v1/"),
            ("https://f.example/", "https://f.example/api/v1/"),
            ("https://f.example/git", "https://f.example/git/api/v1/"),
            (
                "https://f.example/git/?x=1",
                "https://f.example/git/api/v1/",
            ),
        ] {
            assert_eq!(api_base(&input.parse().unwrap()).as_str(), expected);
        }
    }

    #[test]
    fn git_urls() {
        let client = Client::new(&"https://f.example/git/?x=1".parse().unwrap(), "t").unwrap();
        let req = client
            .git_request(Method::GET, "acme", "app", "info/refs")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(
            req.url().as_str(),
            "https://f.example/git/acme/app.git/info/refs"
        );
        assert!(req.headers().contains_key(header::AUTHORIZATION));
        assert!(
            client
                .git_request(Method::GET, "..", "app", "info/refs")
                .is_err()
        );
    }

    #[test]
    fn segments_cannot_escape_their_position() {
        assert_eq!(segment("my-repo_1.x").unwrap(), "my-repo_1.x");
        assert_eq!(segment("feature/x").unwrap(), "feature%2Fx");
        assert_eq!(segment("a b?c#d").unwrap(), "a%20b%3Fc%23d");
        assert_eq!(segment("../admin").unwrap(), "..%2Fadmin");
        for bad in ["", ".", ".."] {
            assert!(segment(bad).is_err(), "{bad:?}");
        }
        assert_eq!(repo_path("o", "r", "pulls/1").unwrap(), "repos/o/r/pulls/1");
        assert!(repo_path("..", "r", "").is_err());

        // The encoded path stays under the API base once joined.
        let base = api_base(&"https://f.example/git".parse().unwrap());
        let path = repo_path("o", "../../../admin", "").unwrap();
        let url = base.join(&path).unwrap();
        assert_eq!(
            url.as_str(),
            "https://f.example/git/api/v1/repos/o/..%2F..%2F..%2Fadmin"
        );
    }
}
