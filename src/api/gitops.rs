use crate::client::{ApiError, ForgejoClient};
use crate::params::{Detail, GetCommitParams, ListCommitsParams};
use crate::util::{enc_path, paged, project_fields, q, repo_path, resolve_page};
use serde_json::Value;

fn looks_like_sha(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

async fn resolve_commit_sha(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
    rev: &str,
) -> Result<String, ApiError> {
    if looks_like_sha(rev) {
        return Ok(rev.to_string());
    }
    let branch_path = repo_path(owner, repo, &format!("branches/{}", enc_path(rev)));
    if let Ok(resp) = client.get(&branch_path, &[]).await
        && let Some(sha) = resp.pointer_sha()
    {
        return Ok(sha);
    }
    let ref_path = repo_path(owner, repo, &format!("git/refs/heads/{}", enc_path(rev)));
    if let Ok(resp) = client.get(&ref_path, &[]).await
        && let Some(sha) = resp.value.pointer("/object/sha").and_then(|s| s.as_str())
    {
        return Ok(sha.to_string());
    }
    let tag_path = repo_path(owner, repo, &format!("git/refs/tags/{}", enc_path(rev)));
    if let Ok(resp) = client.get(&tag_path, &[]).await
        && let Some(sha) = resp.value.pointer("/object/sha").and_then(|s| s.as_str())
    {
        return Ok(sha.to_string());
    }
    Err(ApiError::BadRequest(format!(
        "could not resolve '{rev}' to a commit in {owner}/{repo}"
    )))
}

pub trait RespSha {
    fn pointer_sha(&self) -> Option<String>;
}

impl RespSha for crate::client::Resp {
    fn pointer_sha(&self) -> Option<String> {
        self.value
            .pointer("/commit/sha")
            .or_else(|| self.value.pointer("/commit/id"))
            .and_then(|s| s.as_str())
            .map(str::to_string)
    }
}

pub async fn get_commit(client: &ForgejoClient, p: &GetCommitParams) -> Result<Value, ApiError> {
    let sha = resolve_commit_sha(client, &p.owner, &p.repo, &p.sha).await?;
    let path = repo_path(&p.owner, &p.repo, &format!("git/commits/{sha}"));
    let mut value = client.get(&path, &[]).await?.value;
    let detail = p.detail.unwrap_or(Detail::Stats);
    match detail {
        Detail::None => {
            if let Some(obj) = value.as_object_mut() {
                obj.remove("files");
            }
        }
        Detail::Stats => {
            if let Some(files) = value.get_mut("files").and_then(|f| f.as_array_mut()) {
                for f in files.iter_mut() {
                    if let Some(obj) = f.as_object_mut() {
                        obj.remove("patch");
                        obj.remove("raw_url");
                    }
                }
            }
        }
        Detail::FullPatch => {}
    }
    Ok(value)
}

pub async fn list_commits(
    client: &ForgejoClient,
    p: &ListCommitsParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let mut query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    if let Some(sha) = &p.sha {
        query.push(("sha".to_string(), sha.clone()));
    }
    if let Some(path) = &p.path {
        query.push(("path".to_string(), path.clone()));
    }
    if let Some(since) = &p.since {
        query.push(("since".to_string(), since.clone()));
    }
    if let Some(until) = &p.until {
        query.push(("until".to_string(), until.clone()));
    }
    let path = repo_path(&p.owner, &p.repo, "commits");
    let resp = client.get(&path, &query).await?;
    let mut items = resp.value;
    if let Some(author) = &p.author {
        let a = author.to_lowercase();
        if let Some(arr) = items.as_array_mut() {
            arr.retain(|c| {
                let login = c
                    .pointer("/author/login")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let email = c
                    .pointer("/author/email")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let name = c
                    .pointer("/commit/author/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                login.to_lowercase().contains(&a)
                    || email.to_lowercase().contains(&a)
                    || name.to_lowercase().contains(&a)
            });
        }
    }
    project_fields(&mut items, &p.fields);
    Ok(paged(items, page, per_page, resp.total))
}
