//! Pull request tools: create, read, list, update, merge, and comments.

use rmcp::{
    ErrorData, RoleServer, handler::server::wrapper::Parameters, model::CallToolResult,
    service::RequestContext, tool, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{MAX_PAGES, PAGE_SIZE, PullRef, login, pick, repos::default_merge_style};
use crate::{
    forgejo::{self, ApiError, repo_path},
    server::{ForgejoServer, respond},
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreatePullRequest {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Branch with the changes. Push it before creating the pull request.
    pub head: String,
    /// Branch to merge into. Defaults to the repository's default branch.
    pub base: Option<String>,
    pub title: String,
    /// Description, in Markdown.
    pub body: Option<String>,
    /// Open as a draft (work in progress). Forgejo marks drafts with a `WIP:`
    /// title prefix, which this adds.
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ListState {
    #[default]
    Open,
    Closed,
    All,
}

impl ListState {
    fn as_str(self) -> &'static str {
        match self {
            ListState::Open => "open",
            ListState::Closed => "closed",
            ListState::All => "all",
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListPullRequests {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Which pull requests to list. Default: open.
    #[serde(default)]
    pub state: ListState,
    /// Only pull requests from this head branch.
    pub head: Option<String>,
    /// Only pull requests into this base branch.
    pub base: Option<String>,
    /// Only pull requests opened by this user (login).
    pub author: Option<String>,
    /// Maximum number of results, most recently updated first. Default 30, at most 100.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PullState {
    Open,
    Closed,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdatePullRequest {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Pull request number.
    pub number: u64,
    /// New title.
    pub title: Option<String>,
    /// New description, in Markdown. Replaces the current one.
    pub body: Option<String>,
    /// New base branch.
    pub base: Option<String>,
    /// `closed` to close the pull request, `open` to reopen it.
    pub state: Option<PullState>,
    /// `false` marks a draft as ready for review; `true` turns it back into a
    /// draft (by removing or adding the `WIP:` title prefix).
    pub draft: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MergeMethod {
    Merge,
    Rebase,
    RebaseMerge,
    Squash,
    FastForwardOnly,
}

impl MergeMethod {
    /// Value of Forgejo's `Do` merge option.
    fn as_str(self) -> &'static str {
        match self {
            MergeMethod::Merge => "merge",
            MergeMethod::Rebase => "rebase",
            MergeMethod::RebaseMerge => "rebase-merge",
            MergeMethod::Squash => "squash",
            MergeMethod::FastForwardOnly => "fast-forward-only",
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MergePullRequest {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Pull request number.
    pub number: u64,
    /// How to merge. Defaults to the repository's default merge style.
    pub method: Option<MergeMethod>,
    /// Head commit SHA you reviewed. If set, the merge fails when the branch
    /// has moved since, so that unseen commits are never merged.
    pub head_sha: Option<String>,
    /// Title of the merge or squash commit.
    pub title: Option<String>,
    /// Message of the merge or squash commit.
    pub message: Option<String>,
    /// Delete the head branch after merging.
    pub delete_branch: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateComment {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Pull request number.
    pub number: u64,
    /// Comment text, in Markdown.
    pub body: String,
}

#[tool_router(router = pull_tools, vis = "pub(crate)")]
impl ForgejoServer {
    #[tool(
        description = "Open a pull request from `head` into `base` (default: the repository's \
                       default branch). Push the head branch first.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn create_pull_request(
        &self,
        Parameters(p): Parameters<CreatePullRequest>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(create_pull_request(&client, p).await))
    }

    #[tool(
        description = "Get a pull request: title, description, state, draft, mergeability, \
                       and head/base branches with their commit SHAs.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_pull_request(
        &self,
        Parameters(p): Parameters<PullRef>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(get_pull_request(&client, &p).await))
    }

    #[tool(
        description = "List pull requests of a repository, most recently updated first. \
                       Filter by `head` to find the pull request for a branch.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn list_pull_requests(
        &self,
        Parameters(p): Parameters<ListPullRequests>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(list_pull_requests(&client, p).await))
    }

    #[tool(
        description = "Change a pull request's title, description or base branch, mark it \
                       ready for review (`draft: false`), close it or reopen it. Only the \
                       fields given are changed.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn update_pull_request(
        &self,
        Parameters(p): Parameters<UpdatePullRequest>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(update_pull_request(&client, p).await))
    }

    #[tool(
        description = "Merge a pull request. Branch protection rules and required checks \
                       still apply. Pass `head_sha` to make sure only the commits you \
                       checked are merged.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn merge_pull_request(
        &self,
        Parameters(p): Parameters<MergePullRequest>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(merge_pull_request(&client, p).await))
    }

    #[tool(
        description = "Read the feedback on a pull request: the conversation comments, and \
                       every review with its state and its inline comments on the code \
                       (file path, line, diff hunk, whether resolved).",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn list_pull_request_comments(
        &self,
        Parameters(p): Parameters<PullRef>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(list_pull_request_comments(&client, &p).await))
    }

    #[tool(
        description = "Post a comment on a pull request's conversation, e.g. to answer \
                       review feedback or say which commit fixed it.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn create_pull_request_comment(
        &self,
        Parameters(p): Parameters<CreateComment>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(create_comment(&client, p).await))
    }
}

/// Title prefixes Forgejo treats as "work in progress" by default
/// (`[repository.pull-request] WORK_IN_PROGRESS_PREFIXES`).
const WIP_PREFIXES: [&str; 2] = ["WIP:", "[WIP]"];

fn wip_prefix_len(title: &str) -> Option<usize> {
    WIP_PREFIXES.iter().find_map(|prefix| {
        let head = title.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix).then_some(prefix.len())
    })
}

fn as_draft(title: &str) -> String {
    match wip_prefix_len(title) {
        Some(_) => title.to_owned(),
        None => format!("WIP: {title}"),
    }
}

fn as_ready(title: &str) -> String {
    match wip_prefix_len(title) {
        Some(len) => title[len..].trim_start().to_owned(),
        None => title.to_owned(),
    }
}

/// The fields of a pull request worth showing; `full` adds the description
/// and diff statistics (absent from list results).
fn summarize_pull(pr: &Value, full: bool) -> Value {
    let mut out = pick(
        pr,
        &[
            "number",
            "title",
            "state",
            "draft",
            "merged",
            "mergeable",
            "html_url",
            "created_at",
            "updated_at",
        ],
    );
    out.insert("author".into(), login(&pr["user"]));
    for side in ["head", "base"] {
        let branch = &pr[side];
        let mut b = pick(branch, &["ref", "sha"]);
        if let Some(repo) = branch.get("repo").and_then(|r| r.get("full_name")) {
            b.insert("repo".into(), repo.clone());
        }
        out.insert(side.into(), Value::Object(b));
    }
    if pr["merged"].as_bool() == Some(true) {
        out.extend(pick(pr, &["merged_at", "merge_commit_sha"]));
        out.insert("merged_by".into(), login(&pr["merged_by"]));
    }
    if pr["state"] == "closed" {
        out.extend(pick(pr, &["closed_at"]));
    }
    if full {
        out.extend(pick(
            pr,
            &[
                "body",
                "comments",
                "review_comments",
                "additions",
                "deletions",
                "changed_files",
            ],
        ));
    }
    Value::Object(out)
}

fn pull_path(owner: &str, repo: &str, number: u64) -> Result<String, ApiError> {
    repo_path(owner, repo, &format!("pulls/{number}"))
}

async fn create_pull_request(
    client: &forgejo::Client,
    p: CreatePullRequest,
) -> Result<Value, ApiError> {
    let base = match p.base {
        Some(base) => base,
        None => {
            let repo: Value = client.get(&repo_path(&p.owner, &p.repo, "")?).await?;
            repo["default_branch"]
                .as_str()
                .ok_or_else(|| {
                    ApiError::InvalidArgument("repository has no default branch".into())
                })?
                .to_owned()
        }
    };
    let title = if p.draft { as_draft(&p.title) } else { p.title };
    let body = json!({
        "head": p.head,
        "base": base,
        "title": title,
        "body": p.body.unwrap_or_default(),
    });
    let pr: Value = client
        .post(&repo_path(&p.owner, &p.repo, "pulls")?, &body)
        .await?;
    Ok(summarize_pull(&pr, false))
}

async fn get_pull_request(client: &forgejo::Client, p: &PullRef) -> Result<Value, ApiError> {
    let pr: Value = client.get(&pull_path(&p.owner, &p.repo, p.number)?).await?;
    Ok(summarize_pull(&pr, true))
}

async fn list_pull_requests(
    client: &forgejo::Client,
    p: ListPullRequests,
) -> Result<Value, ApiError> {
    let limit = p.limit.unwrap_or(30).clamp(1, 100) as usize;
    let path = repo_path(&p.owner, &p.repo, "pulls")?;
    let matches = |pr: &Value| {
        let branch_is = |side: &str, want: &Option<String>| {
            want.as_deref()
                .is_none_or(|want| pr[side]["ref"] == want || pr[side]["label"] == want)
        };
        branch_is("head", &p.head) && branch_is("base", &p.base)
    };

    // Forgejo filters by head and base itself since v16; older versions
    // ignore those parameters, so results are also filtered here and pages
    // are read until enough match.
    let mut found = Vec::new();
    for page in 1..=MAX_PAGES {
        let mut query = vec![
            ("state", p.state.as_str().to_owned()),
            ("sort", "recentupdate".to_owned()),
            ("page", page.to_string()),
            ("limit", PAGE_SIZE.to_string()),
        ];
        for (key, value) in [("head", &p.head), ("base", &p.base), ("poster", &p.author)] {
            if let Some(value) = value {
                query.push((key, value.clone()));
            }
        }
        let batch: Vec<Value> = client.get_query(&path, &query).await?;
        let last_page = batch.len() < PAGE_SIZE as usize;
        found.extend(
            batch
                .iter()
                .filter(|pr| !pr.is_null() && matches(pr))
                .map(|pr| summarize_pull(pr, false)),
        );
        if found.len() >= limit || last_page {
            break;
        }
    }
    found.truncate(limit);
    Ok(Value::Array(found))
}

async fn update_pull_request(
    client: &forgejo::Client,
    p: UpdatePullRequest,
) -> Result<Value, ApiError> {
    let path = pull_path(&p.owner, &p.repo, p.number)?;
    let mut body = Map::new();
    let mut title = p.title;
    if let Some(draft) = p.draft {
        let current = match title.take() {
            Some(t) => t,
            None => {
                let pr: Value = client.get(&path).await?;
                pr["title"].as_str().unwrap_or_default().to_owned()
            }
        };
        title = Some(if draft {
            as_draft(&current)
        } else {
            as_ready(&current)
        });
    }
    if let Some(title) = title {
        body.insert("title".into(), title.into());
    }
    if let Some(text) = p.body {
        body.insert("body".into(), text.into());
    }
    if let Some(base) = p.base {
        body.insert("base".into(), base.into());
    }
    if let Some(state) = p.state {
        body.insert("state".into(), json!(state));
    }
    if body.is_empty() {
        return Err(ApiError::InvalidArgument(
            "nothing to update: give at least one of title, body, base, state, draft".into(),
        ));
    }
    let pr: Value = client.patch(&path, &body).await?;
    Ok(summarize_pull(&pr, false))
}

async fn merge_pull_request(
    client: &forgejo::Client,
    p: MergePullRequest,
) -> Result<Value, ApiError> {
    let style = match p.method {
        Some(method) => method.as_str().to_owned(),
        None => default_merge_style(client, &p.owner, &p.repo).await?,
    };
    // `force_merge` (bypassing branch protection) is deliberately never sent.
    let mut body = Map::new();
    body.insert("Do".into(), style.clone().into());
    if let Some(sha) = p.head_sha {
        body.insert("head_commit_id".into(), sha.into());
    }
    if let Some(title) = p.title {
        body.insert("MergeTitleField".into(), title.into());
    }
    if let Some(message) = p.message {
        body.insert("MergeMessageField".into(), message.into());
    }
    if let Some(delete) = p.delete_branch {
        body.insert("delete_branch_after_merge".into(), delete.into());
    }
    let path = pull_path(&p.owner, &p.repo, p.number)?;
    let _: Value = client.post(&format!("{path}/merge"), &body).await?;
    let pr: Value = client.get(&path).await?;
    let mut out = summarize_pull(&pr, false);
    if let Value::Object(map) = &mut out {
        map.insert("merge_style".into(), style.into());
    }
    Ok(out)
}

async fn list_pull_request_comments(
    client: &forgejo::Client,
    p: &PullRef,
) -> Result<Value, ApiError> {
    let issue_comments: Vec<Value> = client
        .get(&repo_path(
            &p.owner,
            &p.repo,
            &format!("issues/{}/comments", p.number),
        )?)
        .await?;
    let conversation: Vec<Value> = issue_comments
        .iter()
        .map(|c| {
            let mut out = pick(c, &["id", "body", "created_at", "updated_at", "html_url"]);
            out.insert("author".into(), login(&c["user"]));
            Value::Object(out)
        })
        .collect();

    let reviews_path = format!("{}/reviews", pull_path(&p.owner, &p.repo, p.number)?);
    let mut reviews = Vec::new();
    for page in 1..=MAX_PAGES {
        let query = [("page", page.to_string()), ("limit", PAGE_SIZE.to_string())];
        let batch: Vec<Value> = client.get_query(&reviews_path, &query).await?;
        let last_page = batch.len() < PAGE_SIZE as usize;
        reviews.extend(batch);
        if last_page {
            break;
        }
    }

    let mut out_reviews = Vec::new();
    for review in &reviews {
        let has_comments = review["comments_count"].as_u64().unwrap_or(0) > 0;
        let has_body = review["body"]
            .as_str()
            .is_some_and(|b| !b.trim().is_empty());
        // Pending review requests carry no feedback.
        if review["state"] == "REQUEST_REVIEW" && !has_comments && !has_body {
            continue;
        }
        let mut out = pick(
            review,
            &[
                "id",
                "state",
                "body",
                "commit_id",
                "submitted_at",
                "stale",
                "dismissed",
                "html_url",
            ],
        );
        out.insert("author".into(), login(&review["user"]));
        let mut inline = Vec::new();
        if has_comments {
            let id = review["id"].as_u64().unwrap_or_default();
            let comments: Vec<Value> = client.get(&format!("{reviews_path}/{id}/comments")).await?;
            inline = comments.iter().map(summarize_review_comment).collect();
        }
        out.insert("comments".into(), Value::Array(inline));
        out_reviews.push(Value::Object(out));
    }

    Ok(json!({ "conversation": conversation, "reviews": out_reviews }))
}

fn summarize_review_comment(c: &Value) -> Value {
    let mut out = pick(
        c,
        &[
            "id",
            "path",
            "body",
            "diff_hunk",
            "commit_id",
            "created_at",
            "html_url",
        ],
    );
    out.insert("author".into(), login(&c["user"]));
    // Forgejo reports a comment on the new side of the diff in `position`
    // and one on the old side in `original_position`; the other is 0.
    let line = |key: &str| c[key].as_u64().filter(|&n| n > 0);
    if let Some(n) = line("position") {
        out.insert("line".into(), n.into());
    }
    if let Some(n) = line("original_position") {
        out.insert("old_line".into(), n.into());
    }
    out.insert(
        "resolved".into(),
        Value::Bool(c.get("resolver").is_some_and(|r| !r.is_null())),
    );
    Value::Object(out)
}

async fn create_comment(client: &forgejo::Client, p: CreateComment) -> Result<Value, ApiError> {
    if p.body.trim().is_empty() {
        return Err(ApiError::InvalidArgument("comment body is empty".into()));
    }
    let path = repo_path(&p.owner, &p.repo, &format!("issues/{}/comments", p.number))?;
    let c: Value = client.post(&path, &json!({ "body": p.body })).await?;
    let mut out = pick(&c, &["id", "html_url", "created_at"]);
    out.insert("author".into(), login(&c["user"]));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_prefix_round_trip() {
        assert_eq!(as_draft("Fix bug"), "WIP: Fix bug");
        assert_eq!(as_draft("WIP: Fix bug"), "WIP: Fix bug");
        assert_eq!(as_draft("[wip] Fix bug"), "[wip] Fix bug");
        assert_eq!(as_ready("WIP: Fix bug"), "Fix bug");
        assert_eq!(as_ready("wip:Fix bug"), "Fix bug");
        assert_eq!(as_ready("[WIP] Fix bug"), "Fix bug");
        assert_eq!(as_ready("Fix bug"), "Fix bug");
        assert_eq!(as_ready("Wiping data"), "Wiping data");
        assert_eq!(as_ready("É"), "É", "non-ASCII titles must not panic");
    }

    #[test]
    fn review_comment_lines() {
        let new_side = json!({ "id": 1, "path": "a.rs", "position": 12, "original_position": 0, "resolver": null });
        let old_side = json!({ "id": 2, "path": "a.rs", "position": 0, "original_position": 7, "resolver": { "login": "x" } });
        let a = summarize_review_comment(&new_side);
        assert_eq!(a["line"], 12);
        assert!(a.get("old_line").is_none());
        assert_eq!(a["resolved"], false);
        let b = summarize_review_comment(&old_side);
        assert_eq!(b["old_line"], 7);
        assert!(b.get("line").is_none());
        assert_eq!(b["resolved"], true);
    }
}
