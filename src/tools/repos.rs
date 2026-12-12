//! Account and repository tools.

use rmcp::{
    ErrorData, RoleServer, handler::server::wrapper::Parameters, model::CallToolResult,
    service::RequestContext, tool, tool_router,
};
use serde_json::{Value, json};

use super::{RepoRef, login, pick};
use crate::{
    forgejo::{self, ApiError},
    server::{ForgejoServer, respond},
};

#[tool_router(router = repo_tools, vis = "pub(crate)")]
impl ForgejoServer {
    #[tool(
        description = "Get the Forgejo user that this server is authenticated as.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_me(&self, ctx: RequestContext<RoleServer>) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(client.get::<Value>("user").await))
    }

    #[tool(
        description = "Get a repository: its default branch (to branch from and to target \
                       pull requests at), clone URLs, the merge styles it allows, and the \
                       permissions of the current user on it. `proxy_clone_url`, when \
                       present, is the URL to clone and push through this server, \
                       authenticating with the same token as for MCP.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_repo(
        &self,
        Parameters(p): Parameters<RepoRef>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        let mut outcome = get_repo(&client, &p.owner, &p.repo).await;
        if let (Ok(Value::Object(repo)), Some(url)) =
            (&mut outcome, self.proxy_clone_url(&p.owner, &p.repo))
        {
            repo.insert("proxy_clone_url".into(), url.into());
        }
        Ok(respond(outcome))
    }
}

async fn get_repo(client: &forgejo::Client, owner: &str, repo: &str) -> Result<Value, ApiError> {
    let r: Value = client.get(&forgejo::repo_path(owner, repo, "")?).await?;
    let mut out = pick(
        &r,
        &[
            "full_name",
            "description",
            "default_branch",
            "clone_url",
            "ssh_url",
            "html_url",
            "private",
            "archived",
            "empty",
            "fork",
            "has_pull_requests",
            "has_actions",
            "default_merge_style",
            "permissions",
        ],
    );
    out.insert("owner".into(), login(&r["owner"]));
    if let Some(parent) = r.get("parent").and_then(|p| p.get("full_name")) {
        out.insert("parent".into(), parent.clone());
    }
    let styles: Vec<&str> = [
        ("allow_merge_commits", "merge"),
        ("allow_rebase", "rebase"),
        ("allow_rebase_explicit", "rebase-merge"),
        ("allow_squash_merge", "squash"),
        ("allow_fast_forward_only_merge", "fast-forward-only"),
    ]
    .into_iter()
    .filter(|(flag, _)| r[*flag].as_bool() == Some(true))
    .map(|(_, style)| style)
    .collect();
    out.insert("allowed_merge_styles".into(), json!(styles));
    Ok(Value::Object(out))
}

/// The repository's default merge style, for merges that do not name one.
pub(crate) async fn default_merge_style(
    client: &forgejo::Client,
    owner: &str,
    repo: &str,
) -> Result<String, ApiError> {
    let r: Value = client.get(&forgejo::repo_path(owner, repo, "")?).await?;
    Ok(r["default_merge_style"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("merge")
        .to_owned())
}
