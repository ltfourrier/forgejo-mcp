pub mod gitops;
pub mod issues;
pub mod orgs;
pub mod pulls;
pub mod repo;
pub mod search;

use crate::client::{ApiError, ForgejoClient};
use serde_json::{Value, json};

pub async fn get_me(client: &ForgejoClient) -> Result<Value, ApiError> {
    Ok(client.get("user", &[]).await?.value)
}

/// Fetch all labels of a repo (paginating), returning the raw label objects.
pub async fn all_labels(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
) -> Result<Vec<Value>, ApiError> {
    let path = crate::util::repo_path(owner, repo, "labels");
    let mut out = Vec::new();
    let mut page = 1u64;
    loop {
        let query = crate::util::q(vec![
            ("page", page.to_string()),
            ("limit", "50".to_string()),
        ]);
        let resp = client.get(&path, &query).await?;
        let arr = resp.value.as_array().cloned().unwrap_or_default();
        let total = resp.total.unwrap_or(arr.len() as u64);
        out.extend(arr);
        if out.len() as u64 >= total || page * 50 >= total {
            break;
        }
        page += 1;
    }
    Ok(out)
}

/// Forgejo's issue API takes label IDs, not names: resolve names to IDs.
pub async fn label_ids(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
    names: &[String],
) -> Result<Vec<i64>, ApiError> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let labels = all_labels(client, owner, repo).await?;
    let mut ids = Vec::new();
    for name in names {
        let found = labels.iter().find(|l| {
            l.get("name")
                .and_then(|n| n.as_str())
                .map(|n| n.eq_ignore_ascii_case(name))
                .unwrap_or(false)
        });
        match found {
            Some(l) => ids.push(l.get("id").and_then(|i| i.as_i64()).unwrap_or(-1)),
            None => {
                return Err(ApiError::BadRequest(format!(
                    "label '{name}' does not exist in {owner}/{repo}"
                )));
            }
        }
    }
    Ok(ids)
}

pub fn with_warnings(mut value: Value, warnings: Vec<String>) -> Value {
    if warnings.is_empty() {
        return value;
    }
    if let Some(obj) = value.as_object_mut() {
        obj.insert("warnings".to_string(), json!(warnings));
    } else {
        value = json!({"result": value, "warnings": warnings});
    }
    value
}

pub fn collect_github_only_warnings(p: &crate::params::IssueWriteParams) -> Vec<String> {
    let mut w = Vec::new();
    if p.state_reason.is_some() {
        w.push("state_reason is GitHub-only and was ignored (Forgejo has no state reasons)".into());
    }
    if p.issue_type.is_some() {
        w.push(
            "type (issue types) is GitHub-only and was ignored (Forgejo has no issue types)".into(),
        );
    }
    if p.issue_fields.is_some() {
        w.push("issue_fields (Projects custom fields) are GitHub-only and were ignored".into());
    }
    if p.parent_issue_number.is_some() || p.parent_owner.is_some() || p.parent_repo.is_some() {
        w.push(
            "parent issue parameters are GitHub-only and were ignored (Forgejo has no sub-issues)"
                .into(),
        );
    }
    if p.duplicate_of.is_some() {
        w.push("duplicate_of is GitHub-only and was ignored".into());
    }
    w
}
