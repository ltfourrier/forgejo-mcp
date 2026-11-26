use crate::client::{ApiError, ForgejoClient};
use crate::params::{
    AddReplyToPullRequestCommentParams, CreatePullRequestParams, ListPullRequestsParams,
    MergeMethod, MergePullRequestParams, PrReadMethod, PullRequestReadParams,
    PullRequestReviewWriteParams, ReviewEvent, ReviewWriteMethod, SortDir,
    UpdatePullRequestBranchParams, UpdatePullRequestParams,
};
use crate::util::{paged, project_fields, q, repo_path, resolve_page};
use serde_json::{Value, json};

fn pr_path(owner: &str, repo: &str, n: i64) -> String {
    repo_path(owner, repo, &format!("pulls/{n}"))
}

pub async fn pull_request_read(
    client: &ForgejoClient,
    p: &PullRequestReadParams,
) -> Result<Value, ApiError> {
    let base = pr_path(&p.owner, &p.repo, p.pullNumber);
    let (page, per_page) = resolve_page(p.page, p.after.clone(), p.perPage);
    match p.method {
        PrReadMethod::Get => Ok(client.get(&base, &[]).await?.value),
        PrReadMethod::GetDiff => {
            let text = client.get_text(&format!("{base}.diff"), &[]).await?;
            Ok(json!({"diff": text}))
        }
        PrReadMethod::GetStatus | PrReadMethod::GetCheckRuns => {
            let pr = client.get(&base, &[]).await?.value;
            let sha = pr
                .pointer("/head/sha")
                .and_then(|s| s.as_str())
                .ok_or_else(|| ApiError::BadRequest("pull request has no head sha".into()))?;
            let commit_path = repo_path(&p.owner, &p.repo, &format!("commits/{sha}"));
            match p.method {
                PrReadMethod::GetStatus => {
                    let combined = client
                        .get(&format!("{commit_path}/status"), &[])
                        .await?
                        .value;
                    Ok(combined)
                }
                _ => {
                    let query = q(vec![
                        ("page", page.to_string()),
                        ("limit", per_page.to_string()),
                    ]);
                    let resp = client
                        .get(&format!("{commit_path}/statuses"), &query)
                        .await?;
                    Ok(paged(resp.value, page, per_page, resp.total))
                }
            }
        }
        PrReadMethod::GetFiles => {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let resp = client.get(&format!("{base}/files"), &query).await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
        PrReadMethod::GetCommits => {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let resp = client.get(&format!("{base}/commits"), &query).await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
        PrReadMethod::GetReviewComments => {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let resp = client.get(&format!("{base}/comments"), &query).await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
        PrReadMethod::GetReviews => {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let resp = client.get(&format!("{base}/reviews"), &query).await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
        PrReadMethod::GetComments => {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let issue_path = repo_path(&p.owner, &p.repo, &format!("issues/{}", p.pullNumber));
            let resp = client
                .get(&format!("{issue_path}/comments"), &query)
                .await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
    }
}

pub async fn list_pull_requests(
    client: &ForgejoClient,
    p: &ListPullRequestsParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let state = p
        .state
        .map(|s| s.as_str().to_string())
        .unwrap_or_else(|| "open".into());
    let mut query = q(vec![
        ("state", state),
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    if let Some(sort) = p.sort {
        let desc = matches!(p.direction, Some(SortDir::Desc) | None);
        let s = match sort {
            crate::params::PrSort::Created => {
                if desc {
                    "newest"
                } else {
                    "oldest"
                }
            }
            crate::params::PrSort::Updated => {
                if desc {
                    "recentupdate"
                } else {
                    "leastupdate"
                }
            }
            crate::params::PrSort::Popularity => "mostcomment",
            crate::params::PrSort::LongRunning => "oldest",
        };
        query.push(("sort".to_string(), s.to_string()));
    }
    let path = repo_path(&p.owner, &p.repo, "pulls");
    let resp = client.get(&path, &query).await?;
    let mut items = resp.value;
    if let Some(arr) = items.as_array_mut() {
        if let Some(base) = &p.base {
            arr.retain(|pr| {
                pr.pointer("/base/ref").and_then(|v| v.as_str()) == Some(base.as_str())
            });
        }
        if let Some(head) = &p.head {
            let (h_user, h_branch) = match head.split_once(':') {
                Some((u, b)) => (Some(u), b),
                None => (None, head.as_str()),
            };
            arr.retain(|pr| {
                let branch_ok = pr.pointer("/head/ref").and_then(|v| v.as_str()) == Some(h_branch);
                let label_ok = pr
                    .pointer("/head/label")
                    .and_then(|v| v.as_str())
                    .map(|l| l.ends_with(h_branch))
                    .unwrap_or(false);
                let user_ok = h_user
                    .map(|u| {
                        pr.pointer("/head/user/login").and_then(|v| v.as_str()) == Some(u)
                            || pr
                                .pointer("/head/repo/owner/login")
                                .and_then(|v| v.as_str())
                                == Some(u)
                    })
                    .unwrap_or(true);
                (branch_ok || label_ok) && user_ok
            });
        }
    }
    project_fields(&mut items, &p.fields);
    Ok(paged(items, page, per_page, resp.total))
}

fn split_reviewers(reviewers: &[String]) -> (Vec<String>, Vec<String>) {
    let mut users = Vec::new();
    let mut teams = Vec::new();
    for r in reviewers {
        if let Some((org, team)) = r.split_once('/') {
            teams.push(format!("{org}/{team}"));
        } else {
            users.push(r.clone());
        }
    }
    (users, teams)
}

async fn set_requested_reviewers(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
    n: i64,
    reviewers: &[String],
) -> Result<(), ApiError> {
    if reviewers.is_empty() {
        return Ok(());
    }
    let (users, teams) = split_reviewers(reviewers);
    let mut body = json!({});
    if !users.is_empty() {
        body["reviewers"] = json!(users);
    }
    if !teams.is_empty() {
        body["team_reviewers"] = json!(teams);
    }
    let path = repo_path(owner, repo, &format!("pulls/{n}/requested_reviewers"));
    client.post(&path, &[], Some(&body)).await?;
    Ok(())
}

pub async fn create_pull_request(
    client: &ForgejoClient,
    p: &CreatePullRequestParams,
) -> Result<Value, ApiError> {
    let path = repo_path(&p.owner, &p.repo, "pulls");
    let mut body = json!({
        "title": p.title,
        "head": p.head,
        "base": p.base,
    });
    if let Some(b) = &p.body {
        body["body"] = json!(b);
    }
    let resp = client.post(&path, &[], Some(&body)).await?;
    let pr = resp.value;
    let mut warnings = Vec::new();
    if p.draft == Some(true) {
        warnings.push(
            "draft is GitHub-only and was ignored (Forgejo has no draft pull requests)".into(),
        );
    }
    if p.maintainer_can_modify.is_some() {
        warnings.push("maintainer_can_modify is GitHub-only and was ignored".into());
    }
    if let Some(reviewers) = &p.reviewers {
        let n = pr
            .get("number")
            .and_then(|n| n.as_i64())
            .ok_or_else(|| ApiError::BadRequest("created pull request has no number".into()))?;
        set_requested_reviewers(client, &p.owner, &p.repo, n, reviewers).await?;
    }
    Ok(crate::api::with_warnings(pr, warnings))
}

pub async fn update_pull_request(
    client: &ForgejoClient,
    p: &UpdatePullRequestParams,
) -> Result<Value, ApiError> {
    let path = pr_path(&p.owner, &p.repo, p.pullNumber);
    let mut body = Value::Object(Default::default());
    if let Some(t) = &p.title {
        body["title"] = json!(t);
    }
    if let Some(b) = &p.body {
        body["body"] = json!(b);
    }
    if let Some(s) = p.state {
        body["state"] = json!(s.as_str());
    }
    if let Some(b) = &p.base {
        body["base"] = json!(b);
    }
    if !body.as_object().map(|o| o.is_empty()).unwrap_or(true) {
        client.patch(&path, &[], Some(&body)).await?;
    }
    if let Some(reviewers) = &p.reviewers {
        set_requested_reviewers(client, &p.owner, &p.repo, p.pullNumber, reviewers).await?;
    }
    let mut warnings = Vec::new();
    if p.draft.is_some() {
        warnings.push(
            "draft is GitHub-only and was ignored (Forgejo has no draft pull requests)".into(),
        );
    }
    if p.maintainer_can_modify.is_some() {
        warnings.push("maintainer_can_modify is GitHub-only and was ignored".into());
    }
    let pr = client.get(&path, &[]).await?.value;
    Ok(crate::api::with_warnings(pr, warnings))
}

pub async fn merge_pull_request(
    client: &ForgejoClient,
    p: &MergePullRequestParams,
) -> Result<Value, ApiError> {
    let path = format!("{}/merge", pr_path(&p.owner, &p.repo, p.pullNumber));
    let style = match p.merge_method.unwrap_or(MergeMethod::Merge) {
        MergeMethod::Merge => "merge",
        MergeMethod::Squash => "squash",
        MergeMethod::Rebase => "rebase",
    };
    let mut body = json!({ "style": style });
    if let Some(t) = &p.commit_title {
        body["merge_title_field"] = json!(t);
    }
    if let Some(m) = &p.commit_message {
        body["merge_message_field"] = json!(m);
    }
    if let Some(sha) = &p.expectedHeadSha {
        body["head_commit_id"] = json!(sha);
    }
    let resp = client.post(&path, &[], Some(&body)).await?;
    let mut value = resp.value;
    if value.get("merged").and_then(|m| m.as_bool()) == Some(false)
        && let Some(obj) = value.as_object_mut()
    {
        obj.insert(
                "warnings".to_string(),
                json!(["Forgejo did not merge the pull request (conflict or unmergeable state); see 'message' in the response"]),
            );
    }
    Ok(value)
}

pub async fn update_pull_request_branch(
    client: &ForgejoClient,
    p: &UpdatePullRequestBranchParams,
) -> Result<Value, ApiError> {
    let path = format!("{}/update", pr_path(&p.owner, &p.repo, p.pullNumber));
    let mut body = json!({ "style": "merge" });
    if let Some(sha) = &p.expectedHeadSha {
        body["head_commit_id"] = json!(sha);
    }
    let resp = client.post(&path, &[], Some(&body)).await?;
    Ok(resp.value)
}

pub async fn pull_request_review_write(
    client: &ForgejoClient,
    p: &PullRequestReviewWriteParams,
) -> Result<Value, ApiError> {
    match p.method {
        ReviewWriteMethod::Create => {
            let path = format!("{}/reviews", pr_path(&p.owner, &p.repo, p.pullNumber));
            let event = match p.event.unwrap_or(ReviewEvent::Comment) {
                ReviewEvent::Approve => "APPROVED",
                ReviewEvent::RequestChanges => "REJECTED",
                ReviewEvent::Comment => "COMMENT",
            };
            let mut body = json!({ "event": event });
            if let Some(b) = &p.body {
                body["body"] = json!(b);
            }
            if let Some(c) = &p.commitID {
                body["commit_id"] = json!(c);
            }
            let resp = client.post(&path, &[], Some(&body)).await?;
            Ok(resp.value)
        }
        ReviewWriteMethod::SubmitPending | ReviewWriteMethod::DeletePending => Err(
            ApiError::BadRequest(
                "Forgejo has no pending reviews; use method 'create' with an 'event' to submit a review directly.".into(),
            ),
        ),
        ReviewWriteMethod::ResolveThread | ReviewWriteMethod::UnresolveThread => Err(
            ApiError::BadRequest(
                "Forgejo review comments cannot be resolved/unresolved as threads; method is not supported.".into(),
            ),
        ),
    }
}

pub async fn add_reply_to_pull_request_comment(
    client: &ForgejoClient,
    p: &AddReplyToPullRequestCommentParams,
) -> Result<Value, ApiError> {
    if p.body.is_none() && p.reaction.is_none() {
        return Err(ApiError::BadRequest(
            "at least one of body or reaction is required".into(),
        ));
    }
    let mut results = Vec::new();
    if let Some(reaction) = p.reaction {
        let path = repo_path(
            &p.owner,
            &p.repo,
            &format!("pulls/comments/{}/reactions", p.commentId),
        );
        let resp = client
            .post(&path, &[], Some(&json!({"content": reaction.as_str()})))
            .await?;
        results.push(json!({"reaction": resp.value}));
    }
    if let Some(body) = &p.body {
        let n = p.pullNumber.ok_or_else(|| {
            ApiError::BadRequest("pullNumber is required when replying with a body".into())
        })?;
        let comments_path = format!("{}/comments", pr_path(&p.owner, &p.repo, n));
        let mut page = 1u64;
        let mut original: Option<Value> = None;
        loop {
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", "50".to_string()),
            ]);
            let resp = client.get(&comments_path, &query).await?;
            if let Some(arr) = resp.value.as_array() {
                if let Some(c) = arr
                    .iter()
                    .find(|c| c.get("id").and_then(|i| i.as_i64()) == Some(p.commentId))
                {
                    original = Some(c.clone());
                    break;
                }
                if arr.is_empty() {
                    break;
                }
            } else {
                break;
            }
            page += 1;
            if page > 100 {
                break;
            }
        }
        let reply_body = match &original {
            Some(c) => {
                let author = c
                    .pointer("/user/login")
                    .and_then(|u| u.as_str())
                    .unwrap_or("unknown");
                let orig = c.get("body").and_then(|b| b.as_str()).unwrap_or("");
                let quoted = orig
                    .lines()
                    .map(|l| format!("> {l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!(
                    "> In reply to comment {author} (#{})\n{quoted}\n\n{body}",
                    p.commentId
                )
            }
            None => format!("> In reply to comment #{}\n\n{body}", p.commentId),
        };
        let issue_path = repo_path(&p.owner, &p.repo, &format!("issues/{n}"));
        let resp = client
            .post(
                &format!("{issue_path}/comments"),
                &[],
                Some(&json!({"body": reply_body})),
            )
            .await?;
        results.push(json!({"reply": resp.value}));
    }
    Ok(json!({
        "results": results,
        "note": "Forgejo has no threaded review replies; a body reply is posted as a pull request conversation comment quoting the original review comment."
    }))
}
