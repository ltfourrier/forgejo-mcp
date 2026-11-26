#![allow(dead_code)]
use rmcp::schemars;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum IssueReadMethod {
    Get,
    GetComments,
    GetSubIssues,
    GetParent,
    GetLabels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum IssueWriteMethod {
    Create,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum PrReadMethod {
    Get,
    GetDiff,
    GetStatus,
    GetFiles,
    GetCommits,
    GetReviewComments,
    GetReviews,
    GetComments,
    GetCheckRuns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum ReviewWriteMethod {
    Create,
    SubmitPending,
    DeletePending,
    ResolveThread,
    UnresolveThread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum SubIssueMethod {
    Add,
    Remove,
    Reprioritize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum ListIssueState {
    Open,
    Closed,
}

impl ListIssueState {
    pub fn as_str(&self) -> &'static str {
        match self {
            ListIssueState::Open => "OPEN",
            ListIssueState::Closed => "CLOSED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum OpenClosed {
    Open,
    Closed,
}

impl OpenClosed {
    pub fn as_str(&self) -> &'static str {
        match self {
            OpenClosed::Open => "open",
            OpenClosed::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum StateReason {
    Completed,
    NotPlanned,
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum OrderBy {
    CreatedAt,
    UpdatedAt,
    Comments,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum Direction {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum PrListState {
    Open,
    Closed,
    All,
}

impl PrListState {
    pub fn as_str(&self) -> &'static str {
        match self {
            PrListState::Open => "open",
            PrListState::Closed => "closed",
            PrListState::All => "all",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum PrSort {
    Created,
    Updated,
    Popularity,
    #[serde(rename = "long-running")]
    #[schemars(rename = "long-running")]
    LongRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum ReviewEvent {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum ResolutionReason {
    Addressed,
    #[serde(rename = "wont-fix")]
    #[schemars(rename = "wont-fix")]
    WontFix,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum SubjectType {
    File,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline, extend("type" = "string"))]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[schemars(inline, extend("type" = "string"))]
pub enum Reaction {
    #[serde(rename = "+1")]
    #[schemars(rename = "+1")]
    PlusOne,
    #[serde(rename = "-1")]
    #[schemars(rename = "-1")]
    MinusOne,
    Laugh,
    Confused,
    Heart,
    Hooray,
    Rocket,
    Eyes,
}

impl Reaction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Reaction::PlusOne => "+1",
            Reaction::MinusOne => "-1",
            Reaction::Laugh => "laugh",
            Reaction::Confused => "confused",
            Reaction::Heart => "heart",
            Reaction::Hooray => "hooray",
            Reaction::Rocket => "rocket",
            Reaction::Eyes => "eyes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum Detail {
    None,
    Stats,
    FullPatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum RepoSearchSort {
    Stars,
    Forks,
    #[serde(rename = "help-wanted-issues")]
    #[schemars(rename = "help-wanted-issues")]
    HelpWantedIssues,
    Updated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum UserSearchSort {
    Followers,
    Repositories,
    Joined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum CommitSearchSort {
    #[serde(rename = "author-date")]
    #[schemars(rename = "author-date")]
    AuthorDate,
    #[serde(rename = "committer-date")]
    #[schemars(rename = "committer-date")]
    CommitterDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum Order {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline, extend("type" = "string"))]
pub enum Affiliation {
    Outside,
    Direct,
    All,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct PushFile {
    #[schemars(description = "path to the file")]
    pub path: String,
    #[schemars(description = "file content")]
    pub content: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum FilesArg {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct IssueReadParams {
    #[schemars(
        description = "The read operation to perform on a single issue. Options: get (issue details), get_comments, get_labels. Forgejo has no sub-issue hierarchy, so get_sub_issues and get_parent return an explicit error."
    )]
    pub method: IssueReadMethod,
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "The number of the issue")]
    pub issue_number: i64,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct IssueWriteParams {
    #[schemars(
        description = "Write operation to perform on a single issue. Options: 'create' creates a new issue, 'update' updates an existing issue."
    )]
    pub method: IssueWriteMethod,
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Issue number to update (required for method=update)")]
    pub issue_number: Option<i64>,
    #[schemars(description = "Issue title")]
    pub title: Option<String>,
    #[schemars(description = "Issue body content")]
    pub body: Option<String>,
    #[schemars(description = "New state")]
    pub state: Option<OpenClosed>,
    #[schemars(
        description = "Reason for the state change. GitHub-only; accepted for compatibility but ignored by Forgejo."
    )]
    pub state_reason: Option<StateReason>,
    #[schemars(
        description = "Labels to apply to this issue (label names; resolved to IDs by this server)"
    )]
    pub labels: Option<Vec<String>>,
    #[schemars(description = "Usernames to assign to this issue")]
    pub assignees: Option<Vec<String>>,
    #[schemars(
        description = "Milestone ID (Forgejo uses the milestone's global ID, not a per-repo number)"
    )]
    pub milestone: Option<i64>,
    #[serde(rename = "type")]
    #[schemars(
        rename = "type",
        description = "Issue type. GitHub-only (Projects issue types); accepted for compatibility but ignored by Forgejo."
    )]
    pub issue_type: Option<String>,
    #[schemars(
        description = "Issue field values (GitHub Projects custom fields). GitHub-only; accepted for compatibility but ignored by Forgejo."
    )]
    pub issue_fields: Option<Vec<Value>>,
    #[schemars(
        description = "Issue number of the parent issue. GitHub-only (sub-issues); accepted for compatibility but ignored by Forgejo."
    )]
    pub parent_issue_number: Option<i64>,
    #[schemars(
        description = "Repository owner of the parent issue. GitHub-only; ignored by Forgejo."
    )]
    pub parent_owner: Option<String>,
    #[schemars(
        description = "Repository name of the parent issue. GitHub-only; ignored by Forgejo."
    )]
    pub parent_repo: Option<String>,
    #[schemars(
        description = "Issue number that this issue is a duplicate of. GitHub-only; ignored by Forgejo."
    )]
    pub duplicate_of: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListIssuesParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(
        description = "Filter by state. When omitted, both open and closed issues are returned."
    )]
    pub state: Option<ListIssueState>,
    #[schemars(description = "Filter by labels (label names)")]
    pub labels: Option<Vec<String>>,
    #[schemars(description = "Filter by date (ISO 8601 timestamp)")]
    pub since: Option<String>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(
        description = "Cursor for pagination. Use the endCursor from the previous response's pageInfo in the 'after' parameter."
    )]
    pub after: Option<String>,
    #[schemars(
        description = "Order issues by field. If provided, 'direction' should also be provided."
    )]
    pub orderBy: Option<OrderBy>,
    #[schemars(description = "Order direction. If provided, 'orderBy' should also be provided.")]
    pub direction: Option<Direction>,
    #[schemars(
        description = "Subset of fields to return for each issue (top-level keys of the issue object)"
    )]
    pub fields: Option<Vec<String>>,
    #[schemars(
        description = "Filter by custom issue field values. GitHub-only (Projects fields); accepted for compatibility but ignored by Forgejo."
    )]
    pub field_filters: Option<Vec<Value>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct AddIssueCommentParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Issue or pull request number to comment on or react to.")]
    pub issue_number: i64,
    #[schemars(description = "Comment content. Required unless reaction is provided.")]
    pub body: Option<String>,
    #[schemars(
        description = "The numeric ID of the issue or pull request comment to react to. Use this for reactions to comments; omit it to react to the issue or pull request itself. Cannot be combined with body."
    )]
    pub comment_id: Option<i64>,
    #[schemars(description = "Emoji reaction to add. Required unless body is provided.")]
    pub reaction: Option<Reaction>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct UpdateIssueCommentParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(
        description = "The numeric ID of the issue or pull request conversation comment to update. Do not use a pull request review comment ID."
    )]
    pub comment_id: i64,
    #[schemars(description = "New comment content")]
    pub body: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct PullRequestReadParams {
    #[schemars(
        description = "Action to specify what pull request data needs to be retrieved. Possible options: get, get_diff, get_status (combined commit status of the head commit), get_files, get_commits, get_review_comments, get_reviews, get_comments (conversation comments), get_check_runs (mapped to commit statuses, the Forgejo equivalent of check runs)."
    )]
    pub method: PrReadMethod,
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(
        description = "Cursor for pagination, used by the paginated methods. Pass the endCursor from the previous page's pageInfo."
    )]
    pub after: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListPullRequestsParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Filter by state (default: open)")]
    pub state: Option<PrListState>,
    #[schemars(description = "Sort by")]
    pub sort: Option<PrSort>,
    #[schemars(description = "Sort direction")]
    pub direction: Option<SortDir>,
    #[schemars(description = "Filter by base branch")]
    pub base: Option<String>,
    #[schemars(
        description = "Filter by head user/org and branch, e.g. 'owner:branch' or just 'branch'"
    )]
    pub head: Option<String>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(
        description = "Subset of fields to return for each pull request (top-level keys of the pull request object)"
    )]
    pub fields: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct CreatePullRequestParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "PR title")]
    pub title: String,
    #[schemars(
        description = "Branch containing changes. Use 'user:branch' for a branch in a fork."
    )]
    pub head: String,
    #[schemars(description = "Branch to merge into")]
    pub base: String,
    #[schemars(description = "PR description")]
    pub body: Option<String>,
    #[schemars(
        description = "Create as draft PR. GitHub-only; Forgejo has no draft pull requests, so this is ignored."
    )]
    pub draft: Option<bool>,
    #[schemars(
        description = "Usernames to request reviews from. Entries of the form 'org/team-slug' are sent as team reviewers."
    )]
    pub reviewers: Option<Vec<String>>,
    #[schemars(description = "Allow maintainer edits. GitHub-only; ignored by Forgejo.")]
    pub maintainer_can_modify: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct UpdatePullRequestParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Pull request number to update")]
    pub pullNumber: i64,
    #[schemars(description = "New title")]
    pub title: Option<String>,
    #[schemars(description = "New description")]
    pub body: Option<String>,
    #[schemars(description = "New state")]
    pub state: Option<OpenClosed>,
    #[schemars(description = "New base branch name")]
    pub base: Option<String>,
    #[schemars(
        description = "Mark pull request as draft (true) or ready for review (false). GitHub-only; ignored by Forgejo."
    )]
    pub draft: Option<bool>,
    #[schemars(description = "Usernames (or 'org/team-slug' teams) to request reviews from")]
    pub reviewers: Option<Vec<String>>,
    #[schemars(description = "Allow maintainer edits. GitHub-only; ignored by Forgejo.")]
    pub maintainer_can_modify: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct MergePullRequestParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
    #[schemars(description = "Merge method")]
    pub merge_method: Option<MergeMethod>,
    #[schemars(description = "Title for merge commit")]
    pub commit_title: Option<String>,
    #[schemars(description = "Extra detail for merge commit")]
    pub commit_message: Option<String>,
    #[schemars(description = "The expected SHA of the pull request's HEAD ref")]
    pub expectedHeadSha: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct UpdatePullRequestBranchParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
    #[schemars(description = "The expected SHA of the pull request's HEAD ref")]
    pub expectedHeadSha: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct PullRequestReviewWriteParams {
    #[schemars(
        description = "The write operation to perform on pull request review. Only 'create' is supported by Forgejo (it submits a review immediately; Forgejo has no pending reviews or resolvable threads)."
    )]
    pub method: ReviewWriteMethod,
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
    #[schemars(
        description = "Review action to perform: APPROVE, REQUEST_CHANGES (mapped to Forgejo REJECTED) or COMMENT."
    )]
    pub event: Option<ReviewEvent>,
    #[schemars(description = "Review comment text")]
    pub body: Option<String>,
    #[schemars(description = "SHA of commit to review")]
    pub commitID: Option<String>,
    #[schemars(
        description = "The node ID of the review thread. GitHub-only; used by resolve_thread/unresolve_thread which Forgejo does not support."
    )]
    pub threadId: Option<String>,
    #[schemars(
        description = "Optional reason for resolving a review thread. GitHub-only; ignored by Forgejo."
    )]
    pub resolutionReason: Option<ResolutionReason>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct AddReplyToPullRequestCommentParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(
        description = "The numeric ID of the pull request review comment to reply or react to."
    )]
    pub commentId: i64,
    #[schemars(
        description = "Pull request number. Required when body is provided. The reply is posted as a pull request conversation comment quoting the original review comment, because Forgejo has no threaded review replies."
    )]
    pub pullNumber: Option<i64>,
    #[schemars(description = "The text of the reply. Required unless reaction is provided.")]
    pub body: Option<String>,
    #[schemars(description = "Emoji reaction to add. Required unless body is provided.")]
    pub reaction: Option<Reaction>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct AddCommentToPendingReviewParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
    #[schemars(description = "The relative path to the file that necessitates a comment")]
    pub path: String,
    #[schemars(description = "The text of the review comment")]
    pub body: String,
    #[schemars(description = "The level at which the comment is targeted")]
    pub subjectType: SubjectType,
    #[schemars(
        description = "The line of the blob in the pull request diff that the comment applies to. For multi-line comments, the last line of the range"
    )]
    pub line: Option<i64>,
    #[schemars(
        description = "For multi-line comments, the first line of the range that the comment applies to"
    )]
    pub startLine: Option<i64>,
    #[schemars(
        description = "The side of the diff to comment on. LEFT indicates the previous state, RIGHT indicates the new state"
    )]
    pub side: Option<Side>,
    #[schemars(
        description = "For multi-line comments, the starting side of the diff that the comment applies to"
    )]
    pub startSide: Option<Side>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct RequestCopilotReviewParams {
    #[schemars(description = "The owner of the repository")]
    pub owner: String,
    #[schemars(description = "The name of the repository")]
    pub repo: String,
    #[schemars(description = "Pull request number")]
    pub pullNumber: i64,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct CreateOrUpdateFileParams {
    #[schemars(description = "Repository owner (username or organization)")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Path where to create/update the file")]
    pub path: String,
    #[schemars(
        description = "Content of the file, exactly as it should appear once written. Do not base64-encode it; this server does that before calling the REST API."
    )]
    pub content: String,
    #[schemars(description = "Commit message")]
    pub message: String,
    #[schemars(description = "Branch to create/update the file in")]
    pub branch: String,
    #[schemars(
        description = "The blob SHA of the file being replaced. Optional: if omitted, this server looks up the current SHA on the branch (required by Forgejo when the file already exists)."
    )]
    pub sha: Option<String>,
    #[schemars(
        description = "Set true to update a symbolic link itself; content must be its new target path. Accepted for compatibility; the Forgejo contents API stores symlinks as regular files."
    )]
    pub allow_symlink_write: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct PushFilesParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Branch to push to")]
    pub branch: String,
    #[schemars(
        description = "Array of file objects to push, each object with path (string) and content (string)"
    )]
    pub files: Vec<PushFile>,
    #[schemars(description = "Commit message")]
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct DeleteFileParams {
    #[schemars(description = "Repository owner (username or organization)")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Path to the file to delete")]
    pub path: String,
    #[schemars(description = "Commit message")]
    pub message: String,
    #[schemars(description = "Branch to delete the file from")]
    pub branch: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetFileContentsParams {
    #[schemars(description = "Repository owner (username or organization)")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Path to file/directory (default: /)")]
    pub path: Option<String>,
    #[serde(rename = "ref")]
    #[schemars(
        rename = "ref",
        description = "Accepts optional git refs such as branch or tag names (e.g. 'main', 'v1.0.0'); 'refs/heads/...' and 'refs/tags/...' prefixes are stripped"
    )]
    pub ref_: Option<String>,
    #[schemars(
        description = "Accepts optional commit SHA. If specified, it will be used instead of ref"
    )]
    pub sha: Option<String>,
    #[schemars(
        description = "Subset of fields to return for each entry when the path is a directory. Ignored when the path is a single file."
    )]
    pub fields: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct CreateBranchParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Name for new branch")]
    pub branch: String,
    #[schemars(description = "Source branch (defaults to repo default)")]
    pub from_branch: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListBranchesParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListTagsParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetTagParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Tag name")]
    pub tag: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetCommitParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Commit SHA, branch name, or tag name")]
    pub sha: String,
    #[schemars(
        description = "Level of detail to include for changed files. 'none' omits files entirely, 'stats' (default) includes per-file metadata without patch content, 'full_patch' additionally includes the unified diff for each file."
    )]
    pub detail: Option<Detail>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListCommitsParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(
        description = "Commit SHA, branch or tag name to list commits of. If not provided, uses the default branch of the repository."
    )]
    pub sha: Option<String>,
    #[schemars(
        description = "Author username or email address to filter commits by (filtered client-side)"
    )]
    pub author: Option<String>,
    #[schemars(description = "Only commits containing this file path will be returned")]
    pub path: Option<String>,
    #[schemars(
        description = "Only commits after this date will be returned (ISO 8601 format: YYYY-MM-DDTHH:MM:SSZ or YYYY-MM-DD)"
    )]
    pub since: Option<String>,
    #[schemars(
        description = "Only commits before this date will be returned (ISO 8601 format: YYYY-MM-DDTHH:MM:SSZ or YYYY-MM-DD)"
    )]
    pub until: Option<String>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(
        description = "Subset of fields to return for each commit (top-level keys of the commit object)"
    )]
    pub fields: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct CreateRepositoryParams {
    #[schemars(description = "Repository name")]
    pub name: String,
    #[schemars(description = "Repository description")]
    pub description: Option<String>,
    #[schemars(
        description = "Organization to create the repository in (omit to create in your personal account)"
    )]
    pub organization: Option<String>,
    #[schemars(
        description = "Whether the repository should be private. Defaults to true (private) when omitted."
    )]
    pub private: Option<bool>,
    #[schemars(description = "Initialize with README")]
    pub autoInit: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ForkRepositoryParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Organization to fork to")]
    pub organization: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListRepositoryCollaboratorsParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(
        description = "Filter by affiliation: 'outside' (outside collaborators), 'direct' (all with permissions), 'all' (all collaborators, default)"
    )]
    pub affiliation: Option<Affiliation>,
    #[schemars(description = "Page number for pagination (default 1, min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (default 30, min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetLabelParams {
    #[schemars(description = "Repository owner (username or organization name)")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Label name.")]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListIssueTypesParams {
    #[schemars(description = "The account owner of the repository or organization.")]
    pub owner: String,
    #[schemars(
        description = "The name of the repository. When omitted, returns org-level issue types directly."
    )]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListIssueFieldsParams {
    #[schemars(
        description = "The account owner of the repository or organization. The name is not case sensitive."
    )]
    pub owner: String,
    #[schemars(
        description = "The name of the repository. When omitted, returns org-level fields directly."
    )]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SubIssueWriteParams {
    #[schemars(
        description = "The action to perform on a single sub-issue: 'add', 'remove' or 'reprioritize'."
    )]
    pub method: SubIssueMethod,
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "The number of the parent issue")]
    pub issue_number: i64,
    #[schemars(description = "The ID of the sub-issue to add. ID is not the same as issue number")]
    pub sub_issue_id: i64,
    #[schemars(
        description = "The ID of the sub-issue to be prioritized after (either after_id OR before_id should be specified)"
    )]
    pub after_id: Option<i64>,
    #[schemars(
        description = "The ID of the sub-issue to be prioritized before (either after_id OR before_id should be specified)"
    )]
    pub before_id: Option<i64>,
    #[schemars(
        description = "When true, replaces the sub-issue's current parent issue. Use with 'add' method only."
    )]
    pub replace_parent: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetTeamsParams {
    #[schemars(
        description = "Username to get teams for. If not provided, uses the authenticated user."
    )]
    pub user: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetTeamMembersParams {
    #[schemars(description = "Organization login (owner) that contains the team.")]
    pub org: String,
    #[schemars(description = "Team slug")]
    pub team_slug: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetLatestReleaseParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct ListReleasesParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(
        description = "Subset of fields to return for each release (top-level keys of the release object)"
    )]
    pub fields: Option<Vec<String>>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct GetReleaseByTagParams {
    #[schemars(description = "Repository owner")]
    pub owner: String,
    #[schemars(description = "Repository name")]
    pub repo: String,
    #[schemars(description = "Tag name (e.g., 'v1.0.0')")]
    pub tag: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchRepositoriesParams {
    #[schemars(
        description = "Repository search query, e.g. 'forgejo in:name,description' or 'topic:rust'. Forgejo supports keyword search plus qualifiers like in:name,description,readme, topic:, user:, org:, language:, stars:>=100, fork:true."
    )]
    pub query: String,
    #[schemars(description = "Sort repositories by field, defaults to best match")]
    pub sort: Option<RepoSearchSort>,
    #[schemars(description = "Sort order")]
    pub order: Option<Order>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(description = "Return minimal repository information (default: true)")]
    pub minimal_output: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchUsersParams {
    #[schemars(
        description = "User search query, e.g. 'john smith' or 'location:berlin'. Keyword search over login, full name and description."
    )]
    pub query: String,
    #[schemars(
        description = "Sort users by number of followers or repositories, or when the person joined. Accepted for compatibility; the Forgejo user search endpoint does not support server-side sorting."
    )]
    pub sort: Option<UserSearchSort>,
    #[schemars(description = "Sort order")]
    pub order: Option<Order>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchIssuesParams {
    #[schemars(
        description = "The search query. Forgejo performs keyword search over issue title and body; a 'state:open' or 'state:closed' qualifier is extracted and applied as a filter. When owner and repo are provided, the search is scoped to that repository."
    )]
    pub query: String,
    #[schemars(
        description = "Optional repository owner. If provided with repo, only issues for this repository are listed."
    )]
    pub owner: Option<String>,
    #[schemars(
        description = "Optional repository name. If provided with owner, only issues for this repository are listed."
    )]
    pub repo: Option<String>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(
        description = "Sort field: 'created', 'updated' or 'comments' are mapped to Forgejo sort orders; other GitHub reaction sorts are ignored."
    )]
    pub sort: Option<String>,
    #[schemars(description = "Sort order")]
    pub order: Option<Order>,
    #[schemars(
        description = "Subset of fields to return for each issue result (top-level keys of the issue object)"
    )]
    pub fields: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchPullRequestsParams {
    #[schemars(
        description = "Search query for pull requests. Forgejo performs keyword search over pull request title and body (scoped to type=pulls); a 'state:open' or 'state:closed' qualifier is extracted and applied as a filter. When owner and repo are provided, the search is scoped to that repository."
    )]
    pub query: String,
    #[schemars(
        description = "Optional repository owner. If provided with repo, only pull requests for this repository are listed."
    )]
    pub owner: Option<String>,
    #[schemars(
        description = "Optional repository name. If provided with owner, only pull requests for this repository are listed."
    )]
    pub repo: Option<String>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
    #[schemars(
        description = "Sort field: 'created', 'updated' or 'comments' are mapped to Forgejo sort orders; other GitHub reaction sorts are ignored."
    )]
    pub sort: Option<String>,
    #[schemars(description = "Sort order")]
    pub order: Option<Order>,
    #[schemars(
        description = "Subset of fields to return for each pull request result (top-level keys of the issue object)"
    )]
    pub fields: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchCommitsParams {
    #[schemars(
        description = "Commit search query. Forgejo's API has no commit search endpoint, so this server approximates it client-side over the default branch: scope with 'repo:owner/repo', 'org:' or 'user:' (unscoped queries search the authenticated user's repositories). Other qualifiers: author:, author-name:, author-email:, committer:, hash:, merge:true|false. Remaining terms must appear in the commit message."
    )]
    pub query: String,
    #[schemars(description = "Sort by author or committer date (defaults to best match)")]
    pub sort: Option<CommitSearchSort>,
    #[schemars(description = "Sort order")]
    pub order: Option<Order>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct SearchCodeParams {
    #[schemars(
        description = "Search query (GitHub code search syntax). Forgejo's API v1 exposes no code search endpoint, so this tool always returns an explicit unsupported error."
    )]
    pub query: String,
    #[schemars(description = "Subset of fields to return for each code search result.")]
    pub fields: Option<Vec<String>>,
    #[schemars(description = "Sort field ('indexed' only)")]
    pub sort: Option<String>,
    #[schemars(description = "Sort order for results")]
    pub order: Option<Order>,
    #[schemars(description = "Page number for pagination (min 1)")]
    pub page: Option<u64>,
    #[schemars(description = "Results per page for pagination (min 1, max 100)")]
    pub perPage: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[allow(non_snake_case)]
pub struct RunSecretScanningParams {
    #[schemars(
        description = "A single string or an array of strings containing file contents, snippets, or diff hunks to scan for secrets. These must be raw contents, not repository file paths."
    )]
    pub files: FilesArg,
    #[schemars(description = "Repository owner (context only; the scan is local)")]
    pub owner: String,
    #[schemars(description = "Repository name (context only; the scan is local)")]
    pub repo: String,
}
