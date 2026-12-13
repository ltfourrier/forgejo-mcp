//! Issue tools: list, read, create, update, and comments.
//!
//! These act on issues only: Forgejo also serves pull requests through its
//! issue API, but a pull request number given to these tools is refused (see
//! [`Kind`]).

use std::collections::BTreeMap;

use rmcp::{
    ErrorData, RoleServer, handler::server::wrapper::Parameters, model::CallToolResult,
    service::RequestContext, tool, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    Kind, ListState, MAX_PAGES, OpenOrClosed, PAGE_SIZE, ensure_kind, issue_path, login, pick,
    post_comment, summarize_comment,
};
use crate::{
    forgejo::{self, ApiError, repo_path, segment},
    server::{ForgejoServer, respond},
};

/// An issue, by repository and number.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct IssueRef {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Issue number, as shown in its URL.
    pub number: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListIssues {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Which issues to list. Default: open.
    #[serde(default)]
    pub state: ListState,
    /// Only issues that have at least one of these labels (by name).
    #[serde(default)]
    pub labels: Vec<String>,
    /// Only issues assigned to this user (login).
    pub assignee: Option<String>,
    /// Only issues opened by this user (login).
    pub author: Option<String>,
    /// Only issues whose title or description contains these words.
    pub query: Option<String>,
    /// Maximum number of results, most recently updated first. Default 30, at most 100.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateIssue {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    pub title: String,
    /// Description, in Markdown.
    pub body: Option<String>,
    /// Labels to add, by name. They must exist in the repository (or its
    /// organization).
    #[serde(default)]
    pub labels: Vec<String>,
    /// Users to assign (logins).
    #[serde(default)]
    pub assignees: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateIssue {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Issue number.
    pub number: u64,
    /// New title.
    pub title: Option<String>,
    /// New description, in Markdown. Replaces the current one.
    pub body: Option<String>,
    /// `closed` to close the issue, `open` to reopen it.
    pub state: Option<OpenOrClosed>,
    /// The issue's labels, by name. Replaces the current set; `[]` removes
    /// them all.
    pub labels: Option<Vec<String>>,
    /// The users assigned (logins). Replaces the current set; `[]` unassigns
    /// everyone.
    pub assignees: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateIssueComment {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Issue number.
    pub number: u64,
    /// Comment text, in Markdown.
    pub body: String,
}

#[tool_router(router = issue_tools, vis = "pub(crate)")]
impl ForgejoServer {
    #[tool(
        description = "List issues of a repository (not pull requests), most recently \
                       updated first. Filter by labels, assignee, author or words in the \
                       text.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn list_issues(
        &self,
        Parameters(p): Parameters<ListIssues>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(list_issues(&client, p).await))
    }

    #[tool(
        description = "Get an issue: title, description, state, labels, assignees, \
                       milestone and number of comments.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_issue(
        &self,
        Parameters(p): Parameters<IssueRef>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(get_issue(&client, &p).await))
    }

    #[tool(
        description = "Open an issue, optionally with labels (by name) and assignees.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn create_issue(
        &self,
        Parameters(p): Parameters<CreateIssue>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(create_issue(&client, p).await))
    }

    #[tool(
        description = "Change an issue's title or description, close or reopen it, or \
                       replace its labels or assignees. Only the fields given are changed.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn update_issue(
        &self,
        Parameters(p): Parameters<UpdateIssue>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(update_issue(&client, p).await))
    }

    #[tool(
        description = "Read the comments on an issue, oldest first.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn list_issue_comments(
        &self,
        Parameters(p): Parameters<IssueRef>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(list_issue_comments(&client, &p).await))
    }

    #[tool(
        description = "Post a comment on an issue. Use create_pull_request_comment for \
                       pull requests.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn create_issue_comment(
        &self,
        Parameters(p): Parameters<CreateIssueComment>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(
            post_comment(&client, &p.owner, &p.repo, p.number, Kind::Issue, &p.body).await,
        ))
    }
}

/// Names of the labels of an issue.
fn label_names(issue: &Value) -> Vec<&str> {
    issue["labels"]
        .as_array()
        .map(|labels| labels.iter().filter_map(|l| l["name"].as_str()).collect())
        .unwrap_or_default()
}

/// Logins of the users assigned to an issue.
fn assignee_logins(issue: &Value) -> Vec<&str> {
    issue["assignees"]
        .as_array()
        .map(|users| users.iter().filter_map(|u| u["login"].as_str()).collect())
        .unwrap_or_default()
}

/// The fields of an issue worth showing; `full` adds the description.
fn summarize_issue(issue: &Value, full: bool) -> Value {
    let mut out = pick(
        issue,
        &[
            "number",
            "title",
            "state",
            "html_url",
            "comments",
            "created_at",
            "updated_at",
        ],
    );
    out.insert("author".into(), login(&issue["user"]));
    out.insert("labels".into(), json!(label_names(issue)));
    out.insert("assignees".into(), json!(assignee_logins(issue)));
    if let Some(milestone) = issue["milestone"]["title"].as_str() {
        out.insert("milestone".into(), milestone.into());
    }
    if issue["state"] == "closed" {
        out.extend(pick(issue, &["closed_at"]));
    }
    if full {
        out.extend(pick(issue, &["body", "is_locked"]));
    }
    Value::Object(out)
}

async fn list_issues(client: &forgejo::Client, p: ListIssues) -> Result<Value, ApiError> {
    let limit = p.limit.unwrap_or(30).clamp(1, 100) as usize;
    let path = repo_path(&p.owner, &p.repo, "issues")?;
    let labels: Vec<&str> = p
        .labels
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    // Forgejo filters by itself, but silently drops labels that do not exist
    // (and old versions ignore some filters), so results are checked here
    // too and pages are read until enough match.
    let matches = |issue: &Value| {
        Kind::of(issue) == Kind::Issue
            && (labels.is_empty() || label_names(issue).iter().any(|l| labels.contains(l)))
            && p.author
                .as_deref()
                .is_none_or(|a| issue["user"]["login"] == a)
            && p.assignee
                .as_deref()
                .is_none_or(|a| assignee_logins(issue).contains(&a))
    };

    let mut found = Vec::new();
    for page in 1..=MAX_PAGES {
        let mut query = vec![
            ("state", p.state.as_str().to_owned()),
            ("type", "issues".to_owned()),
            ("sort", "recentupdate".to_owned()),
            ("page", page.to_string()),
            ("limit", PAGE_SIZE.to_string()),
        ];
        if !labels.is_empty() {
            query.push(("labels", labels.join(",")));
        }
        for (key, value) in [
            ("created_by", &p.author),
            ("assigned_by", &p.assignee),
            ("q", &p.query),
        ] {
            if let Some(value) = value {
                query.push((key, value.clone()));
            }
        }
        let batch: Vec<Value> = client.get_query(&path, &query).await?;
        let last_page = batch.len() < PAGE_SIZE as usize;
        found.extend(
            batch
                .iter()
                .filter(|issue| !issue.is_null() && matches(issue))
                .map(|issue| summarize_issue(issue, false)),
        );
        if found.len() >= limit || last_page {
            break;
        }
    }
    found.truncate(limit);
    Ok(Value::Array(found))
}

/// Reads issue `number`, failing if it is a pull request.
async fn fetch_issue(
    client: &forgejo::Client,
    owner: &str,
    repo: &str,
    number: u64,
) -> Result<Value, ApiError> {
    let issue: Value = client.get(&issue_path(owner, repo, number)?).await?;
    ensure_kind(&issue, number, Kind::Issue)?;
    Ok(issue)
}

async fn get_issue(client: &forgejo::Client, p: &IssueRef) -> Result<Value, ApiError> {
    let issue = fetch_issue(client, &p.owner, &p.repo, p.number).await?;
    Ok(summarize_issue(&issue, true))
}

/// Every page of a list endpoint that takes `page` and `limit`.
async fn read_all(client: &forgejo::Client, path: &str) -> Result<Vec<Value>, ApiError> {
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        let query = [("page", page.to_string()), ("limit", PAGE_SIZE.to_string())];
        let batch: Vec<Value> = client.get_query(path, &query).await?;
        let last_page = batch.len() < PAGE_SIZE as usize;
        all.extend(batch);
        if last_page {
            break;
        }
    }
    Ok(all)
}

/// Turns label names into the IDs Forgejo wants, looking in the repository
/// and then, for names not found there, in its owner's organization labels.
/// An unknown name is an error rather than silently dropped.
async fn label_ids(
    client: &forgejo::Client,
    owner: &str,
    repo: &str,
    names: &[String],
) -> Result<Vec<u64>, ApiError> {
    let names: Vec<&str> = names
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    fn add(known: &mut BTreeMap<String, u64>, labels: Vec<Value>) {
        for label in labels {
            if let (Some(name), Some(id)) = (label["name"].as_str(), label["id"].as_u64()) {
                known.entry(name.to_owned()).or_insert(id);
            }
        }
    }
    let mut known = BTreeMap::new();
    add(
        &mut known,
        read_all(client, &repo_path(owner, repo, "labels")?).await?,
    );
    if names.iter().any(|n| !known.contains_key(*n)) {
        // Owners that are users have no organization labels (404), and
        // reading them needs the read:organization scope (403 without).
        match read_all(client, &format!("orgs/{}/labels", segment(owner)?)).await {
            Ok(labels) => add(&mut known, labels),
            Err(ApiError::Status { status, .. }) if status == 403 || status == 404 => {}
            Err(e) => return Err(e),
        }
    }

    let mut ids = Vec::new();
    let mut unknown = Vec::new();
    for name in names {
        match known.get(name) {
            Some(&id) => ids.push(id),
            None => unknown.push(name),
        }
    }
    if !unknown.is_empty() {
        return Err(ApiError::InvalidArgument(format!(
            "unknown labels: {}; existing labels: {}",
            unknown.join(", "),
            known.keys().cloned().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(ids)
}

async fn create_issue(client: &forgejo::Client, p: CreateIssue) -> Result<Value, ApiError> {
    if p.title.trim().is_empty() {
        return Err(ApiError::InvalidArgument("issue title is empty".into()));
    }
    let labels = label_ids(client, &p.owner, &p.repo, &p.labels).await?;
    let mut body = Map::new();
    body.insert("title".into(), p.title.into());
    body.insert("body".into(), p.body.unwrap_or_default().into());
    if !labels.is_empty() {
        body.insert("labels".into(), json!(labels));
    }
    if !p.assignees.is_empty() {
        body.insert("assignees".into(), json!(p.assignees));
    }
    let issue: Value = client
        .post(&repo_path(&p.owner, &p.repo, "issues")?, &body)
        .await?;
    Ok(summarize_issue(&issue, false))
}

async fn update_issue(client: &forgejo::Client, p: UpdateIssue) -> Result<Value, ApiError> {
    let path = issue_path(&p.owner, &p.repo, p.number)?;
    let mut body = Map::new();
    if let Some(title) = p.title {
        body.insert("title".into(), title.into());
    }
    if let Some(text) = p.body {
        body.insert("body".into(), text.into());
    }
    if let Some(state) = p.state {
        body.insert("state".into(), json!(state));
    }
    if let Some(assignees) = p.assignees {
        body.insert("assignees".into(), json!(assignees));
    }
    if body.is_empty() && p.labels.is_none() {
        return Err(ApiError::InvalidArgument(
            "nothing to update: give at least one of title, body, state, labels, assignees".into(),
        ));
    }
    // Resolve everything before changing anything, so that a bad label name
    // leaves the issue untouched.
    fetch_issue(client, &p.owner, &p.repo, p.number).await?;
    let labels = match &p.labels {
        Some(names) => Some(label_ids(client, &p.owner, &p.repo, names).await?),
        None => None,
    };
    if !body.is_empty() {
        let _: Value = client.patch(&path, &body).await?;
    }
    if let Some(labels) = labels {
        let _: Value = client
            .put(&format!("{path}/labels"), &json!({ "labels": labels }))
            .await?;
    }
    let issue: Value = client.get(&path).await?;
    Ok(summarize_issue(&issue, false))
}

async fn list_issue_comments(client: &forgejo::Client, p: &IssueRef) -> Result<Value, ApiError> {
    fetch_issue(client, &p.owner, &p.repo, p.number).await?;
    let path = format!("{}/comments", issue_path(&p.owner, &p.repo, p.number)?);
    let comments: Vec<Value> = client.get(&path).await?;
    Ok(Value::Array(
        comments.iter().map(summarize_comment).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_summary() {
        let issue = json!({
            "number": 3, "title": "Bug", "state": "closed", "body": "It breaks",
            "user": { "login": "alice" },
            "labels": [{ "id": 1, "name": "bug" }, { "id": 2, "name": "kind/ui" }],
            "assignees": [{ "login": "bob" }],
            "milestone": { "id": 4, "title": "v1" },
            "closed_at": "2026-12-12T10:00:00Z",
            "pull_request": null,
            "repository": { "full_name": "acme/app" },
        });
        let short = summarize_issue(&issue, false);
        assert_eq!(short["labels"], json!(["bug", "kind/ui"]));
        assert_eq!(short["assignees"], json!(["bob"]));
        assert_eq!(short["milestone"], "v1");
        assert_eq!(short["closed_at"], "2026-12-12T10:00:00Z");
        assert!(short.get("body").is_none());
        assert!(short.get("repository").is_none());
        assert_eq!(summarize_issue(&issue, true)["body"], "It breaks");
    }

    #[test]
    fn kind_comes_from_pull_request_field() {
        assert_eq!(Kind::of(&json!({ "pull_request": null })), Kind::Issue);
        assert_eq!(Kind::of(&json!({})), Kind::Issue);
        let pr = json!({ "pull_request": { "merged": false } });
        assert_eq!(Kind::of(&pr), Kind::PullRequest);
        let err = ensure_kind(&pr, 7, Kind::Issue).unwrap_err().to_string();
        assert!(err.contains("#7 is a pull request"), "{err}");
    }
}
