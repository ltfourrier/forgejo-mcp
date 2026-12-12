//! MCP tools, grouped by area. Each group has its own router; [`all_tools`]
//! combines them.
//!
//! Tools return curated JSON rather than Forgejo's raw responses, to keep
//! what the model has to read small and stable across Forgejo versions.
//!
//! [`all_tools`]: crate::server::ForgejoServer::all_tools

mod actions;
mod pulls;
mod repos;

use rmcp::handler::server::router::tool::ToolRouter;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::server::ForgejoServer;

impl ForgejoServer {
    /// Every tool, before any is disabled.
    pub(crate) fn all_tools() -> ToolRouter<Self> {
        Self::repo_tools() + Self::pull_tools() + Self::ci_tools()
    }
}

/// A repository, by owner and name.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct RepoRef {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
}

/// A pull request, by repository and number.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct PullRef {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Pull request number, as shown in its URL.
    pub number: u64,
}

/// Copies `keys` that are present (and not null) in `value` into a new object.
pub(crate) fn pick(value: &Value, keys: &[&str]) -> Map<String, Value> {
    keys.iter()
        .filter_map(|&key| match value.get(key) {
            None | Some(Value::Null) => None,
            Some(v) => Some((key.to_owned(), v.clone())),
        })
        .collect()
}

/// The login of a user object, or null.
pub(crate) fn login(user: &Value) -> Value {
    user.get("login").cloned().unwrap_or(Value::Null)
}

/// Page size used when a tool reads every page of a list.
pub(crate) const PAGE_SIZE: u32 = 50;
/// Upper bound on pages read by one tool call.
pub(crate) const MAX_PAGES: u32 = 20;
