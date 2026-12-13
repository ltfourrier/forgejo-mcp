//! MCP server: tool dispatch, tool disabling and server metadata.
//!
//! The tools themselves live in [`crate::tools`].

use std::{collections::BTreeSet, sync::Arc};

use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::{router::tool::ToolRouter, tool::ToolCallContext},
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock,
        Implementation, ListToolsResult, PaginatedRequestParams, ProtocolVersion, ResultType,
        ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
};

use crate::{auth::Identity, forgejo::ApiError};

/// Names of the tools an identity may not use.
pub type DisabledTools = Arc<BTreeSet<String>>;

#[derive(Clone)]
pub struct ForgejoServer {
    /// Identity used when the request carries none of its own (stdio).
    fixed_identity: Option<Identity>,
    /// Every tool, minus the ones disabled server-wide.
    tool_router: ToolRouter<Self>,
    /// Public base URL of this server (HTTP only), for git proxy URLs.
    public_url: Option<url::Url>,
}

impl ForgejoServer {
    /// Every call acts as the same identity (stdio).
    pub fn single_account(identity: Identity) -> Self {
        let router = Self::router_without(&identity.disabled_tools);
        Self {
            fixed_identity: Some(identity),
            tool_router: router,
            public_url: None,
        }
    }

    /// Each call acts as the [`Identity`] attached to its HTTP request.
    /// `globally_disabled` tools are removed from the server altogether; each
    /// identity's own list is enforced on every request on top of that.
    pub fn per_request_identity(globally_disabled: &BTreeSet<String>) -> Self {
        Self {
            fixed_identity: None,
            tool_router: Self::router_without(globally_disabled),
            public_url: None,
        }
    }

    pub fn with_public_url(mut self, public_url: Option<url::Url>) -> Self {
        self.public_url = public_url;
        self
    }

    /// URL to clone `owner/repo` through this server's git proxy, if known.
    pub(crate) fn proxy_clone_url(&self, owner: &str, repo: &str) -> Option<String> {
        let base = self.public_url.as_ref()?;
        let owner = crate::forgejo::segment(owner).ok()?;
        let repo = crate::forgejo::segment(repo).ok()?;
        Some(format!(
            "{}/git/{owner}/{repo}.git",
            base.as_str().trim_end_matches('/')
        ))
    }

    fn router_without(disabled: &BTreeSet<String>) -> ToolRouter<Self> {
        let mut router = Self::all_tools();
        for name in disabled {
            router.remove_route(name);
        }
        router
    }

    /// Names of every tool this server implements.
    pub fn tool_names() -> BTreeSet<String> {
        Self::all_tools()
            .list_all()
            .into_iter()
            .map(|tool| tool.name.into_owned())
            .collect()
    }

    fn identity(&self, ctx: &RequestContext<RoleServer>) -> Result<Identity, ErrorData> {
        let from_request = ctx
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<Identity>())
            .cloned();
        from_request
            .or_else(|| self.fixed_identity.clone())
            .ok_or_else(|| ErrorData::internal_error("request has no Forgejo identity", None))
    }

    pub(crate) fn client(
        &self,
        ctx: &RequestContext<RoleServer>,
    ) -> Result<crate::forgejo::Client, ErrorData> {
        Ok(self.identity(ctx)?.client)
    }
}

/// Validates tool names from the configuration. An unknown name is an error
/// rather than a no-op, so that a typo cannot leave a tool enabled.
pub fn parse_disabled_tools<S: AsRef<str>>(
    names: impl IntoIterator<Item = S>,
) -> anyhow::Result<BTreeSet<String>> {
    let known = ForgejoServer::tool_names();
    let mut disabled = BTreeSet::new();
    for name in names {
        let name = name.as_ref().trim();
        if name.is_empty() {
            continue;
        }
        anyhow::ensure!(
            known.contains(name),
            "unknown tool {name:?} in disabled tools; known tools: {}",
            known.iter().cloned().collect::<Vec<_>>().join(", ")
        );
        disabled.insert(name.to_owned());
    }
    Ok(disabled)
}

impl ServerHandler for ForgejoServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let identity = self.identity(&context)?;
        if identity.disabled_tools.contains(request.name.as_ref()) {
            tracing::warn!(agent = %identity.name, tool = %request.name, "rejected call to a disabled tool");
            // Same answer as for a tool that does not exist.
            return Err(ErrorData::invalid_params("tool not found", None));
        }
        let call = ToolCallContext::new(self, request, context);
        self.tool_router.call(call).await
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        rmcp::handler::server::common::reject_cursor(request.as_ref())?;
        let identity = self.identity(&context)?;
        let tools = self
            .tool_router
            .list_all()
            .into_iter()
            .filter(|tool| !identity.disabled_tools.contains(tool.name.as_ref()))
            .collect();
        // The list depends on who asks: never let it be cached as shared.
        let cache_hints = context
            .protocol_version()
            .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28);
        Ok(ListToolsResult {
            result_type: Some(ResultType::COMPLETE),
            tools,
            meta: None,
            next_cursor: None,
            ttl_ms: cache_hints.then_some(0),
            cache_scope: cache_hints.then_some(CacheScope::Private),
        })
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        // Used for request header validation only; calls still go through
        // `call_tool`, which enforces the per-identity list.
        self.tool_router.get(name).cloned()
    }
}

const INSTRUCTIONS: &str = "\
Tools for working with repositories, pull requests and issues on a Forgejo instance. \
Repositories are named by `owner` and `repo`; pull requests and issues by their `number`. \
Typical loop: get_repo for the default branch and clone URL (prefer `proxy_clone_url` when \
present: it accepts this server's credentials); push a branch with git; \
create_pull_request; get_commit_status on the head SHA to follow CI; when CI fails, \
list_action_runs for that SHA and get_action_run_logs for the failing jobs; \
list_pull_request_comments to read review feedback, then push fixes and reply with \
create_pull_request_comment. Issues have their own tools (list_issues, get_issue, \
create_issue, update_issue, list_issue_comments, create_issue_comment), which refuse \
pull request numbers.";

/// Turns the outcome of a Forgejo call into a tool result.
///
/// Forgejo errors are reported to the model as tool errors (not protocol
/// errors) so that it can see what went wrong and react.
pub(crate) fn respond(outcome: Result<serde_json::Value, ApiError>) -> CallToolResult {
    match outcome {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
        },
        Err(err) => {
            tracing::warn!(error = %err, "tool call failed");
            CallToolResult::error(vec![ContentBlock::text(err.to_string())])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_known() {
        let names = ForgejoServer::tool_names();
        let expected = [
            "create_issue",
            "create_issue_comment",
            "create_pull_request",
            "create_pull_request_comment",
            "get_action_run_logs",
            "get_commit_status",
            "get_issue",
            "get_me",
            "get_pull_request",
            "get_repo",
            "list_action_runs",
            "list_issue_comments",
            "list_issues",
            "list_pull_request_comments",
            "list_pull_requests",
            "merge_pull_request",
            "update_issue",
            "update_pull_request",
        ];
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            expected
        );
    }

    #[test]
    fn disabled_tool_names_are_checked() {
        let parsed = parse_disabled_tools([" merge_pull_request", "", "get_me "]).unwrap();
        assert_eq!(
            parsed.into_iter().collect::<Vec<_>>(),
            ["get_me", "merge_pull_request"]
        );
        let err = parse_disabled_tools(["merge_pr"]).unwrap_err().to_string();
        assert!(err.contains("unknown tool \"merge_pr\""), "{err}");
    }

    #[test]
    fn disabled_tools_are_removed_from_the_router() {
        let disabled = parse_disabled_tools(["merge_pull_request"]).unwrap();
        let server = ForgejoServer::per_request_identity(&disabled);
        assert!(!server.tool_router.has_route("merge_pull_request"));
        assert!(server.get_tool("merge_pull_request").is_none());
        assert!(server.tool_router.has_route("get_me"));
    }
}
