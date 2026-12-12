//! Client authentication for the HTTP transport.
//!
//! Each client bearer token maps to an [`Identity`]: the Forgejo account that
//! tool calls made with that token act as. Forgejo tokens never leave the
//! server. Identities are resolved per HTTP request, not per MCP session, so a
//! session can never act with credentials other than the ones presented on
//! the current request.

use std::{collections::BTreeSet, sync::Arc};

use anyhow::Context;

use crate::{
    config::{AuthMode, Forgejo, HttpConfig, MIN_CLIENT_TOKEN_LEN, TokenMap},
    forgejo,
    server::{DisabledTools, parse_disabled_tools},
};

/// The Forgejo account a request acts as.
#[derive(Clone)]
pub struct Identity {
    /// Label for logs: the agent name, or `default` for the server-wide account.
    pub name: String,
    pub client: forgejo::Client,
    /// Tools this identity may not list or call: the server-wide list plus
    /// its own.
    pub disabled_tools: DisabledTools,
}

/// Missing or invalid client credentials.
#[derive(Debug, PartialEq, Eq)]
pub struct Unauthorized;

pub enum Authenticator {
    /// No client authentication: every request acts as this identity.
    Open(Box<Identity>),
    /// Client token -> identity.
    Tokens(Vec<(String, Identity)>),
}

impl Authenticator {
    pub fn from_config(
        http: &HttpConfig,
        forgejo: &Forgejo,
        globally_disabled: &BTreeSet<String>,
    ) -> anyhow::Result<Self> {
        let ignored = |what: &str, set: bool| {
            if set {
                tracing::warn!("{what} is ignored with --auth {:?}", http.auth_mode);
            }
        };
        let default_identity = |why| -> anyhow::Result<Identity> {
            Ok(Identity {
                name: "default".into(),
                client: forgejo::Client::new(&forgejo.base_url, forgejo.require_token(why)?)?,
                disabled_tools: Arc::new(globally_disabled.clone()),
            })
        };
        Ok(match http.auth_mode {
            AuthMode::None => {
                ignored("MCP_AUTH_TOKEN", http.auth_token.is_some());
                ignored("MCP_TOKENS_FILE", http.tokens_file.is_some());
                Authenticator::Open(Box::new(default_identity("with --auth none")?))
            }
            AuthMode::Static => {
                ignored("MCP_TOKENS_FILE", http.tokens_file.is_some());
                let client_token = http.auth_token.clone().ok_or_else(|| {
                    anyhow::anyhow!(
                        "MCP_AUTH_TOKEN (or --auth-token) is required with --auth static"
                    )
                })?;
                anyhow::ensure!(
                    client_token.len() >= MIN_CLIENT_TOKEN_LEN,
                    "MCP_AUTH_TOKEN must be at least {MIN_CLIENT_TOKEN_LEN} characters"
                );
                Authenticator::Tokens(vec![(
                    client_token,
                    default_identity("with --auth static")?,
                )])
            }
            AuthMode::TokenMap => {
                ignored("MCP_AUTH_TOKEN", http.auth_token.is_some());
                ignored("FORGEJO_TOKEN", forgejo.token.is_some());
                let path = http.tokens_file.as_deref().ok_or_else(|| {
                    anyhow::anyhow!(
                        "MCP_TOKENS_FILE (or --tokens-file) is required with --auth token-map"
                    )
                })?;
                let map = TokenMap::load(path)?;
                tracing::info!(agents = map.agents.len(), "loaded tokens file");
                Self::from_token_map(&forgejo.base_url, map, globally_disabled)?
            }
        })
    }

    pub fn from_token_map(
        base_url: &url::Url,
        map: TokenMap,
        globally_disabled: &BTreeSet<String>,
    ) -> anyhow::Result<Self> {
        let base = forgejo::Client::new(base_url, "")?;
        let mut entries = Vec::with_capacity(map.agents.len());
        for a in map.agents {
            let own = parse_disabled_tools(&a.disabled_tools)
                .with_context(|| format!("agent {:?}", a.name))?;
            let disabled: BTreeSet<String> = globally_disabled.union(&own).cloned().collect();
            if !own.is_empty() {
                tracing::info!(agent = %a.name, tools = ?own, "tools disabled for agent");
            }
            let identity = Identity {
                name: a.name,
                client: base.with_token(&a.forgejo_token),
                disabled_tools: Arc::new(disabled),
            };
            entries.push((a.client_token, identity));
        }
        Ok(Authenticator::Tokens(entries))
    }

    pub fn requires_credentials(&self) -> bool {
        matches!(self, Authenticator::Tokens(_))
    }

    /// Resolves the bearer token presented by a client.
    pub fn authenticate(&self, bearer: Option<&str>) -> Result<Identity, Unauthorized> {
        match self {
            Authenticator::Open(identity) => Ok((**identity).clone()),
            Authenticator::Tokens(entries) => {
                let token = bearer.filter(|t| !t.is_empty()).ok_or(Unauthorized)?;
                // Check every entry so timing does not reveal which one matched.
                let mut found = None;
                for (client_token, identity) in entries {
                    if constant_time_eq(token.as_bytes(), client_token.as_bytes()) {
                        found = Some(identity);
                    }
                }
                found.cloned().ok_or(Unauthorized)
            }
        }
    }
}

/// Compares two byte strings without short-circuiting on the first mismatch.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
