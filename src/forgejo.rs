//! Minimal Forgejo REST API client (`/api/v1`).

use reqwest::{Method, RequestBuilder, StatusCode, header};
use serde::de::DeserializeOwned;
use url::Url;

use crate::config::Forgejo;

/// Errors returned by the Forgejo client.
#[derive(Debug)]
pub enum ApiError {
    /// Transport-level failure (DNS, connection, timeout, invalid body).
    Http(reqwest::Error),
    /// Forgejo answered with a non-success status.
    Status { status: StatusCode, message: String },
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Http(e) => write!(f, "request to Forgejo failed: {e}"),
            ApiError::Status { status, message } => {
                write!(f, "Forgejo returned {status}: {message}")
            }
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
    api_base: Url,
    token: String,
}

impl Client {
    pub fn new(config: &Forgejo) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("forgejo-mcp/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            api_base: api_base(&config.base_url),
            token: config.token.clone(),
        })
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
        send(self.request(Method::GET, path)).await
    }
}

async fn send<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ApiError> {
    let response = request.send().await?;
    let status = response.status();
    if status.is_success() {
        return Ok(response.json().await?);
    }
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
        .unwrap_or(body);
    Err(ApiError::Status { status, message })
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
}
