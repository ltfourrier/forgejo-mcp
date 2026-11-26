use crate::client::{ApiError, ForgejoClient};
use crate::params::{
    AddIssueCommentParams, IssueReadMethod, IssueReadParams, IssueWriteMethod, IssueWriteParams,
    ListIssuesParams, UpdateIssueCommentParams,
};
use crate::util::{enc_path, paged, project_fields, q, repo_path, resolve_page};
use serde_json::{Value, json};

pub async fn issue_read(client: &ForgejoClient, p: &IssueReadParams) -> Result<Value, ApiError> {
    let base = repo_path(&p.owner, &p.repo, &format!("issues/{}", p.issue_number));
    match p.method {
        IssueReadMethod::Get => Ok(client.get(&base, &[]).await?.value),
        IssueReadMethod::GetComments => {
            let (page, per_page) = resolve_page(p.page, None, p.perPage);
            let query = q(vec![
                ("page", page.to_string()),
                ("limit", per_page.to_string()),
            ]);
            let resp = client.get(&format!("{base}/comments"), &query).await?;
            Ok(paged(resp.value, page, per_page, resp.total))
        }
        IssueReadMethod::GetLabels => {
            let resp = client.get(&format!("{base}/labels"), &[]).await?;
            Ok(resp.value)
        }
        IssueReadMethod::GetSubIssues => Err(ApiError::BadRequest(
            "Forgejo does not support sub-issues (issue hierarchy); method 'get_sub_issues' is not available.".into(),
        )),
        IssueReadMethod::GetParent => Err(ApiError::BadRequest(
            "Forgejo does not support sub-issues (issue hierarchy); method 'get_parent' is not available.".into(),
        )),
    }
}

pub async fn issue_write(client: &ForgejoClient, p: &IssueWriteParams) -> Result<Value, ApiError> {
    let base = repo_path(&p.owner, &p.repo, "issues");
    let label_ids = match &p.labels {
        Some(names) => Some(crate::api::label_ids(client, &p.owner, &p.repo, names).await?),
        None => None,
    };
    let mut warnings = crate::api::collect_github_only_warnings(p);

    let result = match p.method {
        IssueWriteMethod::Create => {
            let title = p.title.clone().ok_or_else(|| {
                ApiError::BadRequest("title is required when method=create".into())
            })?;
            let mut body = json!({
                "title": title,
            });
            if let Some(b) = &p.body {
                body["body"] = json!(b);
            }
            if let Some(a) = &p.assignees {
                body["assignees"] = json!(a);
            }
            if let Some(l) = &label_ids {
                body["labels"] = json!(l);
            }
            if let Some(m) = p.milestone {
                body["milestone"] = json!(m);
            }
            let resp = client.post(&base, &[], Some(&body)).await?;
            let mut value = resp.value;
            if let Some(state) = p.state {
                let n = value
                    .get("number")
                    .and_then(|n| n.as_i64())
                    .ok_or_else(|| ApiError::BadRequest("created issue has no number".into()))?;
                let issue_path = repo_path(&p.owner, &p.repo, &format!("issues/{n}"));
                let edit = json!({ "state": state.as_str() });
                value = client.patch(&issue_path, &[], Some(&edit)).await?.value;
            }
            value
        }
        IssueWriteMethod::Update => {
            let n = p.issue_number.ok_or_else(|| {
                ApiError::BadRequest("issue_number is required when method=update".into())
            })?;
            let issue_path = repo_path(&p.owner, &p.repo, &format!("issues/{n}"));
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
            if let Some(a) = &p.assignees {
                body["assignees"] = json!(a);
            }
            if let Some(l) = &label_ids {
                body["labels"] = json!(l);
            }
            if let Some(m) = p.milestone {
                body["milestone"] = json!(m);
            }
            if body.as_object().map(|o| o.is_empty()).unwrap_or(true) {
                return Err(ApiError::BadRequest(
                    "method=update requires at least one of title, body, state, labels, assignees, milestone".into(),
                ));
            }
            client.patch(&issue_path, &[], Some(&body)).await?.value
        }
    };

    if label_ids.is_some() {
        warnings.push(format!(
            "note: Forgejo references labels by ID; label names were resolved for {}/{}",
            p.owner, p.repo
        ));
    }
    Ok(crate::api::with_warnings(result, warnings))
}

pub async fn list_issues(client: &ForgejoClient, p: &ListIssuesParams) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, p.after.clone(), p.perPage);
    let mut query = q(vec![
        ("type", "issues".to_string()),
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let state = match p.state {
        Some(s) => s.as_str().to_lowercase(),
        None => "all".to_string(),
    };
    query.push(("state".to_string(), state));
    if let Some(labels) = &p.labels {
        let ids = crate::api::label_ids(client, &p.owner, &p.repo, labels).await?;
        query.push((
            "labels".to_string(),
            ids.iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    if let Some(since) = &p.since {
        query.push(("since".to_string(), since.clone()));
    }
    if let (Some(order_by), direction) = (p.orderBy, p.direction) {
        let desc = matches!(direction, Some(crate::params::Direction::Desc) | None);
        let sort = match order_by {
            crate::params::OrderBy::CreatedAt => {
                if desc {
                    "newest"
                } else {
                    "oldest"
                }
            }
            crate::params::OrderBy::UpdatedAt => {
                if desc {
                    "recentupdate"
                } else {
                    "leastupdate"
                }
            }
            crate::params::OrderBy::Comments => {
                if desc {
                    "mostcomment"
                } else {
                    "leastcomment"
                }
            }
        };
        query.push(("sort".to_string(), sort.to_string()));
    }
    let path = repo_path(&p.owner, &p.repo, "issues");
    let resp = client.get(&path, &query).await?;
    let mut items = resp.value;
    project_fields(&mut items, &p.fields);
    let mut out = paged(items, page, per_page, resp.total);
    if p.field_filters.is_some() {
        out.as_object_mut().unwrap().insert(
            "warnings".to_string(),
            json!(["field_filters (Projects custom fields) are GitHub-only and were ignored"]),
        );
    }
    Ok(out)
}

pub async fn add_issue_comment(
    client: &ForgejoClient,
    p: &AddIssueCommentParams,
) -> Result<Value, ApiError> {
    if p.body.is_none() && p.reaction.is_none() {
        return Err(ApiError::BadRequest(
            "at least one of body or reaction is required".into(),
        ));
    }
    if p.body.is_some() && p.comment_id.is_some() {
        return Err(ApiError::BadRequest(
            "comment_id (reaction target) cannot be combined with body".into(),
        ));
    }
    let issue_path = repo_path(&p.owner, &p.repo, &format!("issues/{}", p.issue_number));
    let mut results = Vec::new();

    if let Some(body) = &p.body {
        let resp = client
            .post(
                &format!("{issue_path}/comments"),
                &[],
                Some(&json!({"body": body})),
            )
            .await?;
        results.push(json!({"comment": resp.value}));
    }
    if let Some(reaction) = p.reaction {
        let content = reaction.as_str();
        let resp = match p.comment_id {
            Some(id) => {
                let path = repo_path(
                    &p.owner,
                    &p.repo,
                    &format!("issues/comments/{id}/reactions"),
                );
                client
                    .post(&path, &[], Some(&json!({"content": content})))
                    .await?
            }
            None => {
                client
                    .post(
                        &format!("{issue_path}/reactions"),
                        &[],
                        Some(&json!({"content": content})),
                    )
                    .await?
            }
        };
        results.push(json!({"reaction": resp.value}));
    }
    Ok(json!({"results": results}))
}

pub async fn update_issue_comment(
    client: &ForgejoClient,
    p: &UpdateIssueCommentParams,
) -> Result<Value, ApiError> {
    let path = repo_path(
        &p.owner,
        &p.repo,
        &format!("issues/comments/{}", p.comment_id),
    );
    Ok(client
        .patch(&path, &[], Some(&json!({"body": p.body})))
        .await?
        .value)
}

pub async fn get_label(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
    name: &str,
) -> Result<Value, ApiError> {
    let path = repo_path(owner, repo, &format!("labels/{}", enc_path(name)));
    Ok(client.get(&path, &[]).await?.value)
}
