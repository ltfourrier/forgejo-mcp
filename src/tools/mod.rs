//! MCP tools, grouped by area. Each group has its own router; [`all_tools`]
//! combines them.
//!
//! Tools return curated JSON rather than Forgejo's raw responses, to keep
//! what the model has to read small and stable across Forgejo versions.
//!
//! [`all_tools`]: crate::server::ForgejoServer::all_tools

mod actions;
mod issues;
mod pulls;
mod repos;

use rmcp::handler::server::router::tool::ToolRouter;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    forgejo::{self, ApiError, repo_path},
    server::ForgejoServer,
};

impl ForgejoServer {
    /// Every tool, before any is disabled.
    pub(crate) fn all_tools() -> ToolRouter<Self> {
        Self::repo_tools() + Self::pull_tools() + Self::issue_tools() + Self::ci_tools()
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

/// Which items of a list to return.
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ListState {
    #[default]
    Open,
    Closed,
    All,
}

impl ListState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ListState::Open => "open",
            ListState::Closed => "closed",
            ListState::All => "all",
        }
    }
}

/// State to set on an issue or pull request.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OpenOrClosed {
    Open,
    Closed,
}

/// Issues and pull requests share their numbers, and some Forgejo endpoints
/// accept both. Tools check which one a number is, so that the issue tools
/// cannot act on pull requests (and the other way round): disabling a pull
/// request tool must not leave a way around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Issue,
    PullRequest,
}

impl Kind {
    pub(crate) fn of(issue: &Value) -> Self {
        match issue.get("pull_request") {
            None | Some(Value::Null) => Kind::Issue,
            Some(_) => Kind::PullRequest,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Kind::Issue => "an issue",
            Kind::PullRequest => "a pull request",
        }
    }

    fn tools(self) -> &'static str {
        match self {
            Kind::Issue => "the issue tools",
            Kind::PullRequest => "the pull request tools",
        }
    }
}

/// Fails unless `issue` (as returned by Forgejo's issue API) is a `want`.
pub(crate) fn ensure_kind(issue: &Value, number: u64, want: Kind) -> Result<(), ApiError> {
    let kind = Kind::of(issue);
    if kind == want {
        return Ok(());
    }
    Err(ApiError::InvalidArgument(format!(
        "#{number} is {}, not {}; use {}",
        kind.noun(),
        want.noun(),
        kind.tools()
    )))
}

/// `issues/{number}` of a repository.
pub(crate) fn issue_path(owner: &str, repo: &str, number: u64) -> Result<String, ApiError> {
    repo_path(owner, repo, &format!("issues/{number}"))
}

/// Posts a comment on the conversation of issue or pull request `number`
/// (in Forgejo, pull request conversations are issue comments), after
/// checking that `number` is a `kind`.
pub(crate) async fn post_comment(
    client: &forgejo::Client,
    owner: &str,
    repo: &str,
    number: u64,
    kind: Kind,
    body: &str,
) -> Result<Value, ApiError> {
    if body.trim().is_empty() {
        return Err(ApiError::InvalidArgument("comment body is empty".into()));
    }
    let path = issue_path(owner, repo, number)?;
    let issue: Value = client.get(&path).await?;
    ensure_kind(&issue, number, kind)?;
    let c: Value = client
        .post(&format!("{path}/comments"), &json!({ "body": body }))
        .await?;
    let mut out = pick(&c, &["id", "html_url", "created_at"]);
    out.insert("author".into(), login(&c["user"]));
    Ok(Value::Object(out))
}

/// The fields of a conversation comment worth showing.
pub(crate) fn summarize_comment(c: &Value) -> Value {
    let mut out = pick(c, &["id", "body", "created_at", "updated_at", "html_url"]);
    out.insert("author".into(), login(&c["user"]));
    Value::Object(out)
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
