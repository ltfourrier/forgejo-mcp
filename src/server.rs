use crate::api;
use crate::client::{ApiError, ForgejoClient};
use crate::params::*;
use crate::secrets;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ErrorData as McpError, ServerHandler, tool, tool_handler, tool_router};
use serde_json::Value;

fn ok(value: Value) -> Result<CallToolResult, McpError> {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

fn fail(e: ApiError) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(format!(
        "Forgejo request failed: {e}"
    ))]))
}

fn unsupported(feature: &str, detail: &str) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(format!(
        "Not supported by Forgejo: {feature}. {detail}"
    ))]))
}

macro_rules! call {
    ($f:path, $c:expr, $p:expr) => {
        match $f($c, &$p).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    };
}

#[derive(Clone)]
pub struct ForgejoServer {
    client: ForgejoClient,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl ForgejoServer {
    pub fn new(client: ForgejoClient) -> Self {
        Self {
            client,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Get details of the authenticated Forgejo user. Use this when a request is about the user's own profile, or when information is missing to build other tool calls."
    )]
    async fn get_me(&self) -> Result<CallToolResult, McpError> {
        match api::get_me(&self.client).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Get information about a specific issue in a Forgejo repository. method: get (issue details), get_comments, get_labels. Forgejo has no sub-issue hierarchy, so get_sub_issues/get_parent return an explicit error."
    )]
    async fn issue_read(
        &self,
        Parameters(p): Parameters<IssueReadParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::issues::issue_read, &self.client, p)
    }

    #[tool(
        description = "Create a new or update an existing issue in a Forgejo repository. Labels are given by name and resolved to IDs; milestone is a milestone ID. GitHub-only parameters (state_reason, type, issue_fields, parent_*, duplicate_of) are accepted for compatibility and reported as ignored warnings."
    )]
    async fn issue_write(
        &self,
        Parameters(p): Parameters<IssueWriteParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::issues::issue_write, &self.client, p)
    }

    #[tool(
        description = "List issues in a Forgejo repository (pull requests excluded). For pagination, use the endCursor from the previous response's pageInfo in the 'after' parameter. When state is omitted, both open and closed issues are returned."
    )]
    async fn list_issues(
        &self,
        Parameters(p): Parameters<ListIssuesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::issues::list_issues, &self.client, p)
    }

    #[tool(
        description = "Add a comment and/or reaction to a specific issue or issue comment in a Forgejo repository. Use this tool with pull requests as well (pass the pull request number as issue_number). At least one of body or reaction is required."
    )]
    async fn add_issue_comment(
        &self,
        Parameters(p): Parameters<AddIssueCommentParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::issues::add_issue_comment, &self.client, p)
    }

    #[tool(
        description = "Update the body of an existing issue or pull request conversation comment in a Forgejo repository. This tool cannot update pull request review comments."
    )]
    async fn update_issue_comment(
        &self,
        Parameters(p): Parameters<UpdateIssueCommentParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::issues::update_issue_comment, &self.client, p)
    }

    #[tool(
        description = "Get information on a specific pull request in a Forgejo repository. method: get, get_diff, get_status (combined commit status of the head commit), get_files, get_commits, get_review_comments, get_reviews, get_comments (conversation comments), get_check_runs (mapped to commit statuses)."
    )]
    async fn pull_request_read(
        &self,
        Parameters(p): Parameters<PullRequestReadParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::pull_request_read, &self.client, p)
    }

    #[tool(
        description = "List pull requests in a Forgejo repository. If the user specifies an author, use search_pull_requests instead. base/head filters are applied client-side."
    )]
    async fn list_pull_requests(
        &self,
        Parameters(p): Parameters<ListPullRequestsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::list_pull_requests, &self.client, p)
    }

    #[tool(
        description = "Create a new pull request in a Forgejo repository. head may be 'user:branch' for a fork. Reviewers of the form 'org/team-slug' are requested as team reviewers. draft and maintainer_can_modify are GitHub-only and ignored."
    )]
    async fn create_pull_request(
        &self,
        Parameters(p): Parameters<CreatePullRequestParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::create_pull_request, &self.client, p)
    }

    #[tool(description = "Update an existing pull request in a Forgejo repository.")]
    async fn update_pull_request(
        &self,
        Parameters(p): Parameters<UpdatePullRequestParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::update_pull_request, &self.client, p)
    }

    #[tool(
        description = "Merge a pull request in a Forgejo repository. merge_method maps to Forgejo merge styles (merge/squash/rebase)."
    )]
    async fn merge_pull_request(
        &self,
        Parameters(p): Parameters<MergePullRequestParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::merge_pull_request, &self.client, p)
    }

    #[tool(
        description = "Update the branch of a pull request with the latest changes from the base branch (merged into the head branch)."
    )]
    async fn update_pull_request_branch(
        &self,
        Parameters(p): Parameters<UpdatePullRequestBranchParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::update_pull_request_branch, &self.client, p)
    }

    #[tool(
        description = "Create and/or submit a review of a pull request in a Forgejo repository. Only method 'create' is supported: Forgejo submits reviews immediately (event APPROVE/REQUEST_CHANGES/COMMENT; REQUEST_CHANGES maps to REJECTED). submit_pending, delete_pending, resolve_thread and unresolve_thread return an explicit error."
    )]
    async fn pull_request_review_write(
        &self,
        Parameters(p): Parameters<PullRequestReviewWriteParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::pulls::pull_request_review_write, &self.client, p)
    }

    #[tool(
        description = "Add a reply and/or reaction to an existing pull request review comment. A reaction is added to the review comment; a body reply is posted as a pull request conversation comment quoting the original (Forgejo has no threaded replies). At least one of body or reaction is required."
    )]
    async fn add_reply_to_pull_request_comment(
        &self,
        Parameters(p): Parameters<AddReplyToPullRequestCommentParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(
            api::pulls::add_reply_to_pull_request_comment,
            &self.client,
            p
        )
    }

    #[tool(
        description = "Add review comment to the requester's latest pending pull request review. Not supported by Forgejo: Forgejo has no pending reviews."
    )]
    async fn add_comment_to_pending_review(
        &self,
        Parameters(_p): Parameters<AddCommentToPendingReviewParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "pending pull request reviews",
            "Forgejo has no pending reviews; use pull_request_review_write with method 'create' to comment on a pull request directly.",
        )
    }

    #[tool(
        description = "Request a GitHub Copilot code review for a pull request. Not supported by Forgejo: there is no Copilot integration."
    )]
    async fn request_copilot_review(
        &self,
        Parameters(_p): Parameters<RequestCopilotReviewParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "Copilot code review requests",
            "Forgejo has no Copilot integration; request a human review with pull_request_review_write or create_pull_request reviewers instead.",
        )
    }

    #[tool(
        description = "Create or update a single file in a Forgejo repository. If the file exists and no sha is provided, this server looks up the current blob SHA on the branch. Content is sent exactly as given (base64 encoding is done by this server); do not use this tool for local file operations."
    )]
    async fn create_or_update_file(
        &self,
        Parameters(p): Parameters<CreateOrUpdateFileParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::create_or_update_file, &self.client, p)
    }

    #[tool(
        description = "Push multiple files to a Forgejo repository branch. Note: the Forgejo contents API creates one commit per file, so files are committed in sequence with the same message (there is no single multi-file commit endpoint)."
    )]
    async fn push_files(
        &self,
        Parameters(p): Parameters<PushFilesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::push_files, &self.client, p)
    }

    #[tool(
        description = "Delete a file from a Forgejo repository. The current blob SHA is looked up automatically."
    )]
    async fn delete_file(
        &self,
        Parameters(p): Parameters<DeleteFileParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::delete_file, &self.client, p)
    }

    #[tool(
        description = "Get the contents of a file or directory from a Forgejo repository. For files, the base64 content is returned as-is plus a decoded_content field with the UTF-8 text."
    )]
    async fn get_file_contents(
        &self,
        Parameters(p): Parameters<GetFileContentsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::get_file_contents, &self.client, p)
    }

    #[tool(description = "Create a new branch in a Forgejo repository")]
    async fn create_branch(
        &self,
        Parameters(p): Parameters<CreateBranchParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::create_branch, &self.client, p)
    }

    #[tool(description = "List branches in a Forgejo repository")]
    async fn list_branches(
        &self,
        Parameters(p): Parameters<ListBranchesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::list_branches, &self.client, p)
    }

    #[tool(description = "List git tags in a Forgejo repository")]
    async fn list_tags(
        &self,
        Parameters(p): Parameters<ListTagsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::list_tags, &self.client, p)
    }

    #[tool(
        description = "Get details about a specific git tag in a Forgejo repository (annotated tag objects are included under tag_object)"
    )]
    async fn get_tag(
        &self,
        Parameters(p): Parameters<GetTagParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::get_tag, &self.client, p)
    }

    #[tool(
        description = "Get details for a commit from a Forgejo repository. sha may be a commit SHA, branch or tag name. detail: none (no files), stats (default, file metadata without patches), full_patch (includes unified diffs)."
    )]
    async fn get_commit(
        &self,
        Parameters(p): Parameters<GetCommitParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::gitops::get_commit, &self.client, p)
    }

    #[tool(
        description = "Get list of commits of a branch in a Forgejo repository (defaults to the default branch). The author filter is applied client-side. Returns at least 30 results per page by default, up to 100 with perPage."
    )]
    async fn list_commits(
        &self,
        Parameters(p): Parameters<ListCommitsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::gitops::list_commits, &self.client, p)
    }

    #[tool(
        description = "Create a new Forgejo repository in your account or a specified organization"
    )]
    async fn create_repository(
        &self,
        Parameters(p): Parameters<CreateRepositoryParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::create_repository, &self.client, p)
    }

    #[tool(description = "Fork a Forgejo repository to your account or a specified organization")]
    async fn fork_repository(
        &self,
        Parameters(p): Parameters<ForkRepositoryParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::fork_repository, &self.client, p)
    }

    #[tool(
        description = "List collaborators of a Forgejo repository. Results are paginated; use the pageInfo endCursor with the page parameter for the next page."
    )]
    async fn list_repository_collaborators(
        &self,
        Parameters(p): Parameters<ListRepositoryCollaboratorsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::list_repository_collaborators, &self.client, p)
    }

    #[tool(description = "Get a specific label from a Forgejo repository.")]
    async fn get_label(
        &self,
        Parameters(p): Parameters<GetLabelParams>,
    ) -> Result<CallToolResult, McpError> {
        match api::issues::get_label(&self.client, &p.owner, &p.repo, &p.name).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "List supported issue types for a repository or its owner organization. Not supported by Forgejo: Forgejo has no issue types."
    )]
    async fn list_issue_types(
        &self,
        Parameters(_p): Parameters<ListIssueTypesParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "issue types",
            "Forgejo has no issue types; GitHub Projects issue types do not exist in the Forgejo API.",
        )
    }

    #[tool(
        description = "List issue fields for a repository or organization. Not supported by Forgejo: GitHub Projects custom fields do not exist in the Forgejo API."
    )]
    async fn list_issue_fields(
        &self,
        Parameters(_p): Parameters<ListIssueFieldsParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "issue fields (Projects custom fields)",
            "Forgejo has no Projects custom fields; use labels and milestones instead.",
        )
    }

    #[tool(
        description = "Add, remove or reprioritize a sub-issue of a parent issue. Not supported by Forgejo: Forgejo has no sub-issues."
    )]
    async fn sub_issue_write(
        &self,
        Parameters(_p): Parameters<SubIssueWriteParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "sub-issues",
            "Forgejo has no sub-issue hierarchy; use issue_write with labels or a task list in the issue body instead.",
        )
    }

    #[tool(
        description = "Get details of the teams the user is a member of in Forgejo organizations. Limited to organizations accessible with current credentials."
    )]
    async fn get_teams(
        &self,
        Parameters(p): Parameters<GetTeamsParams>,
    ) -> Result<CallToolResult, McpError> {
        match api::orgs::get_teams(&self.client, p.user.as_deref()).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Get member usernames of a specific team in a Forgejo organization. Limited to organizations accessible with current credentials."
    )]
    async fn get_team_members(
        &self,
        Parameters(p): Parameters<GetTeamMembersParams>,
    ) -> Result<CallToolResult, McpError> {
        match api::orgs::get_team_members(&self.client, &p.org, &p.team_slug).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "Get the latest release in a Forgejo repository")]
    async fn get_latest_release(
        &self,
        Parameters(p): Parameters<GetLatestReleaseParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::get_latest_release, &self.client, p)
    }

    #[tool(description = "List releases in a Forgejo repository")]
    async fn list_releases(
        &self,
        Parameters(p): Parameters<ListReleasesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::list_releases, &self.client, p)
    }

    #[tool(description = "Get a specific release by its tag name in a Forgejo repository")]
    async fn get_release_by_tag(
        &self,
        Parameters(p): Parameters<GetReleaseByTagParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::repo::get_release_by_tag, &self.client, p)
    }

    #[tool(
        description = "Find Forgejo repositories by name, description, readme, topics, or other metadata. Query supports keywords plus qualifiers like in:name,description, topic:, user:, org:, language:, stars:>=100, fork:true."
    )]
    async fn search_repositories(
        &self,
        Parameters(p): Parameters<SearchRepositoriesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::search::search_repositories, &self.client, p)
    }

    #[tool(
        description = "Find Forgejo users by username, real name, or other profile information. Useful for locating developers, contributors, or team members."
    )]
    async fn search_users(
        &self,
        Parameters(p): Parameters<SearchUsersParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::search::search_users, &self.client, p)
    }

    #[tool(
        description = "Search issues in Forgejo using keyword matching over title and body (the GitHub connector uses semantic search; Forgejo offers keyword search). A state:open/state:closed qualifier is extracted as a filter. When owner and repo are provided, the search is scoped to that repository, otherwise it spans all repositories visible to the token."
    )]
    async fn search_issues(
        &self,
        Parameters(p): Parameters<SearchIssuesParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::search::search_issues, &self.client, p)
    }

    #[tool(
        description = "Search for pull requests in Forgejo (issue search scoped to type=pulls). Same keyword-search semantics as search_issues."
    )]
    async fn search_pull_requests(
        &self,
        Parameters(p): Parameters<SearchPullRequestsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::search::search_pull_requests, &self.client, p)
    }

    #[tool(
        description = "Search for commits in Forgejo. Forgejo's API has no commit search endpoint, so this server approximates GitHub commit search client-side over the default branch of the scoped repositories (repo:, org:, user: qualifiers; author:, hash:, merge: filters; remaining terms matched against the commit message)."
    )]
    async fn search_commits(
        &self,
        Parameters(p): Parameters<SearchCommitsParams>,
    ) -> Result<CallToolResult, McpError> {
        call!(api::search::search_commits, &self.client, p)
    }

    #[tool(
        description = "Fast code search across Forgejo repositories. Not supported: Forgejo's API v1 exposes no code search endpoint (the web UI code indexer is not available over the REST API)."
    )]
    async fn search_code(
        &self,
        Parameters(_p): Parameters<SearchCodeParams>,
    ) -> Result<CallToolResult, McpError> {
        unsupported(
            "code search",
            "Forgejo's API v1 has no code search endpoint. Use get_file_contents to read specific files, or search_issues/search_repositories instead.",
        )
    }

    #[tool(
        description = "Scan file contents, snippets, or diff hunks (provided directly as content) for secrets such as API keys, passwords, tokens, and credentials. The scan runs locally with regex patterns (Forgejo has no secret scanning API); matches are redacted. owner/repo are context only."
    )]
    async fn run_secret_scanning(
        &self,
        Parameters(p): Parameters<RunSecretScanningParams>,
    ) -> Result<CallToolResult, McpError> {
        let files: Vec<String> = match &p.files {
            FilesArg::One(s) => vec![s.clone()],
            FilesArg::Many(v) => v.clone(),
        };
        if files.iter().all(|f| f.is_empty()) {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "content must not be empty".to_string(),
            )]));
        }
        ok(secrets::scan(&files))
    }
}

#[tool_handler(
    name = "forgejo-mcp",
    version = "0.1.0",
    instructions = "MCP server backed by a Forgejo instance's /api/v1 REST API. It exposes the same tool surface as the GitHub MCP connector (get_me, issue_read, pull_request_read, search_*, ...). Configure it with --url (or FORGEJO_URL) pointing at the Forgejo instance and --token (or FORGEJO_TOKEN) holding an access token. Tools that have no Forgejo equivalent (Copilot reviews, Projects issue fields/types, sub-issues, code search, pending reviews) are exposed for compatibility and return an explicit 'not supported by Forgejo' error. Differences vs GitHub: labels/milestones are referenced by ID (label names are resolved automatically), the milestone parameter is a milestone ID, list tools return {items, pageInfo} with page-number cursors, and push_files creates one commit per file because the Forgejo contents API has no multi-file commit endpoint."
)]
impl ServerHandler for ForgejoServer {}
