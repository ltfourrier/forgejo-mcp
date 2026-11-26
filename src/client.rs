use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use reqwest::{Client, Method, Url};
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Forgejo returned HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("HTTP request failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("invalid URL: {0}")]
    Url(#[from] url::ParseError),
}

pub struct Resp {
    pub value: Value,
    pub total: Option<u64>,
}

#[derive(Clone)]
pub struct ForgejoClient {
    http: Client,
    api_base: String,
}

impl ForgejoClient {
    pub fn new(base_url: &str, token: &str) -> Result<Self, ApiError> {
        let trimmed = base_url.trim_end_matches('/');
        let api_base = if trimmed.ends_with("/api/v1") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/api/v1")
        };
        Url::parse(&api_base)?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        let auth = HeaderValue::from_str(&format!("token {token}"))
            .map_err(|e| ApiError::BadRequest(format!("invalid token: {e}")))?;
        headers.insert(AUTHORIZATION, auth);
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(concat!("forgejo-mcp/", env!("CARGO_PKG_VERSION"))),
        );
        let http = Client::builder().default_headers(headers).build()?;
        Ok(Self { http, api_base })
    }

    fn url(&self, encoded_path: &str, query: &[(String, String)]) -> Result<Url, ApiError> {
        let mut s = format!("{}/{}", self.api_base, encoded_path);
        if !query.is_empty() {
            s.push('?');
            for (i, (k, v)) in query.iter().enumerate() {
                if i > 0 {
                    s.push('&');
                }
                s.push_str(&crate::util::enc_query(k));
                s.push('=');
                s.push_str(&crate::util::enc_query(v));
            }
        }
        Ok(Url::parse(&s)?)
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Resp, ApiError> {
        let url = self.url(path, query)?;
        let mut req = self.http.request(method, url);
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let headers = resp.headers().clone();
        let text = resp.text().await?;
        if !status.is_success() {
            let message = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| text.trim().to_string());
            return Err(ApiError::Http {
                status: status.as_u16(),
                message,
            });
        }
        let total = headers
            .get("x-total-count")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => Value::String(text),
            }
        };
        Ok(Resp { value, total })
    }

    pub async fn get(&self, path: &str, query: &[(String, String)]) -> Result<Resp, ApiError> {
        self.request(Method::GET, path, query, None).await
    }

    pub async fn post(
        &self,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Resp, ApiError> {
        self.request(Method::POST, path, query, body).await
    }

    pub async fn put(
        &self,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Resp, ApiError> {
        self.request(Method::PUT, path, query, body).await
    }

    pub async fn patch(
        &self,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Resp, ApiError> {
        self.request(Method::PATCH, path, query, body).await
    }

    pub async fn delete(
        &self,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Resp, ApiError> {
        self.request(Method::DELETE, path, query, body).await
    }

    pub async fn get_text(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<String, ApiError> {
        let url = self.url(path, query)?;
        let resp = self.http.request(Method::GET, url).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            let message = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| text.trim().to_string());
            return Err(ApiError::Http {
                status: status.as_u16(),
                message,
            });
        }
        Ok(text)
    }
}
