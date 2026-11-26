use crate::client::{ApiError, ForgejoClient};
use crate::params::{
    CreateBranchParams, CreateOrUpdateFileParams, CreateRepositoryParams, DeleteFileParams,
    ForkRepositoryParams, GetFileContentsParams, GetLatestReleaseParams, GetReleaseByTagParams,
    GetTagParams, ListBranchesParams, ListReleasesParams, ListRepositoryCollaboratorsParams,
    ListTagsParams, PushFilesParams,
};
use crate::util::{enc_path, paged, q, repo_path, resolve_page};
use base64::Engine;
use serde_json::{Value, json};

fn normalize_ref(r: Option<&str>) -> Option<String> {
    r.map(|r| {
        r.trim_start_matches("refs/heads/")
            .trim_start_matches("refs/tags/")
            .trim_start_matches("refs/pull/")
            .to_string()
    })
    .filter(|s| !s.is_empty())
}

pub async fn get_file_contents(
    client: &ForgejoClient,
    p: &GetFileContentsParams,
) -> Result<Value, ApiError> {
    let path_arg = p.path.clone().unwrap_or_else(|| "/".to_string());
    let trimmed = path_arg.trim_matches('/');
    let rest = if trimmed.is_empty() {
        "contents".to_string()
    } else {
        format!("contents/{}", enc_path(trimmed))
    };
    let path = repo_path(&p.owner, &p.repo, &rest);
    let mut query: Vec<(String, String)> = Vec::new();
    if let Some(sha) = &p.sha {
        query.push(("ref".to_string(), sha.clone()));
    } else if let Some(r) = normalize_ref(p.ref_.as_deref()) {
        query.push(("ref".to_string(), r));
    }
    let resp = client.get(&path, &query).await?;
    let mut value = resp.value;
    if let Some(obj) = value.as_object_mut()
        && obj.get("type").and_then(|t| t.as_str()) == Some("file")
        && let Some(content) = obj.get("content").and_then(|c| c.as_str())
        && obj.get("encoding").and_then(|e| e.as_str()) == Some("base64")
    {
        let cleaned: String = content.chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&cleaned)
            && let Ok(text) = String::from_utf8(bytes)
        {
            obj.insert("decoded_content".to_string(), json!(text));
        }
    }
    if let Some(fields) = &p.fields
        && let Some(arr) = value.as_array_mut()
    {
        for item in arr.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                let keep = fields.clone();
                obj.retain(|k, _| keep.iter().any(|f| f == k));
            }
        }
    }
    Ok(value)
}

async fn lookup_sha(
    client: &ForgejoClient,
    owner: &str,
    repo: &str,
    path: &str,
    branch: &str,
) -> Result<Option<String>, ApiError> {
    let rest = format!("contents/{}", enc_path(path.trim_start_matches('/')));
    let p = repo_path(owner, repo, &rest);
    let query = q(vec![("ref", branch.to_string())]);
    match client.get(&p, &query).await {
        Ok(resp) => Ok(resp
            .value
            .get("sha")
            .and_then(|s| s.as_str())
            .map(str::to_string)),
        Err(ApiError::Http { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

pub async fn create_or_update_file(
    client: &ForgejoClient,
    p: &CreateOrUpdateFileParams,
) -> Result<Value, ApiError> {
    let mut warnings = Vec::new();
    if p.allow_symlink_write == Some(true) {
        warnings.push(
            "allow_symlink_write is GitHub-specific; the Forgejo contents API stores the content as given".into(),
        );
    }
    let sha = match &p.sha {
        Some(s) => Some(s.clone()),
        None => lookup_sha(client, &p.owner, &p.repo, &p.path, &p.branch).await?,
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(p.content.as_bytes());
    let mut body = json!({
        "content": encoded,
        "message": p.message,
        "branch": p.branch,
    });
    if let Some(sha) = sha {
        body["sha"] = json!(sha);
    }
    let rest = format!("contents/{}", enc_path(p.path.trim_start_matches('/')));
    let path = repo_path(&p.owner, &p.repo, &rest);
    let resp = client.put(&path, &[], Some(&body)).await?;
    Ok(crate::api::with_warnings(resp.value, warnings))
}

pub async fn push_files(client: &ForgejoClient, p: &PushFilesParams) -> Result<Value, ApiError> {
    if p.files.is_empty() {
        return Err(ApiError::BadRequest("files must not be empty".into()));
    }
    let mut commits = Vec::new();
    for f in &p.files {
        let single = CreateOrUpdateFileParams {
            owner: p.owner.clone(),
            repo: p.repo.clone(),
            path: f.path.clone(),
            content: f.content.clone(),
            message: p.message.clone(),
            branch: p.branch.clone(),
            sha: None,
            allow_symlink_write: None,
        };
        let resp = create_or_update_file(client, &single).await?;
        commits.push(resp);
    }
    Ok(json!({
        "commits": commits,
        "note": "The Forgejo contents API creates one commit per file (there is no multi-file commit endpoint), so each file was committed in sequence with the same message."
    }))
}

pub async fn delete_file(client: &ForgejoClient, p: &DeleteFileParams) -> Result<Value, ApiError> {
    let sha = lookup_sha(client, &p.owner, &p.repo, &p.path, &p.branch)
        .await?
        .ok_or_else(|| {
            ApiError::BadRequest(format!(
                "file '{}' not found on branch '{}'",
                p.path, p.branch
            ))
        })?;
    let body = json!({
        "message": p.message,
        "sha": sha,
        "branch": p.branch,
    });
    let rest = format!("contents/{}", enc_path(p.path.trim_start_matches('/')));
    let path = repo_path(&p.owner, &p.repo, &rest);
    Ok(client.delete(&path, &[], Some(&body)).await?.value)
}

pub async fn create_branch(
    client: &ForgejoClient,
    p: &CreateBranchParams,
) -> Result<Value, ApiError> {
    let mut body = json!({ "new_branch_name": p.branch });
    if let Some(from) = &p.from_branch {
        body["old_branch_name"] = json!(from);
    }
    let path = repo_path(&p.owner, &p.repo, "branches");
    Ok(client.post(&path, &[], Some(&body)).await?.value)
}

pub async fn list_branches(
    client: &ForgejoClient,
    p: &ListBranchesParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let path = repo_path(&p.owner, &p.repo, "branches");
    let resp = client.get(&path, &query).await?;
    Ok(paged(resp.value, page, per_page, resp.total))
}

pub async fn list_tags(client: &ForgejoClient, p: &ListTagsParams) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let path = repo_path(&p.owner, &p.repo, "tags");
    let resp = client.get(&path, &query).await?;
    Ok(paged(resp.value, page, per_page, resp.total))
}

pub async fn get_tag(client: &ForgejoClient, p: &GetTagParams) -> Result<Value, ApiError> {
    let ref_path = repo_path(
        &p.owner,
        &p.repo,
        &format!("git/refs/tags/{}", enc_path(&p.tag)),
    );
    let ref_info = client.get(&ref_path, &[]).await?.value;
    let mut out = ref_info.clone();
    let obj_type = ref_info
        .pointer("/object/type")
        .and_then(|t| t.as_str())
        .unwrap_or("");
    let sha = ref_info
        .pointer("/object/sha")
        .and_then(|s| s.as_str())
        .unwrap_or("");
    if obj_type == "tag" && !sha.is_empty() {
        let tag_path = repo_path(&p.owner, &p.repo, &format!("git/tags/{sha}"));
        if let Ok(tag_obj) = client.get(&tag_path, &[]).await {
            out["tag_object"] = tag_obj.value;
        }
    }
    Ok(out)
}

pub async fn create_repository(
    client: &ForgejoClient,
    p: &CreateRepositoryParams,
) -> Result<Value, ApiError> {
    let mut body = json!({
        "name": p.name,
        "private": p.private.unwrap_or(true),
    });
    if let Some(d) = &p.description {
        body["description"] = json!(d);
    }
    if let Some(a) = p.autoInit {
        body["auto_init"] = json!(a);
    }
    let path = match &p.organization {
        Some(org) => format!("orgs/{}/repos", enc_path(org)),
        None => "user/repos".to_string(),
    };
    Ok(client.post(&path, &[], Some(&body)).await?.value)
}

pub async fn fork_repository(
    client: &ForgejoClient,
    p: &ForkRepositoryParams,
) -> Result<Value, ApiError> {
    let path = repo_path(&p.owner, &p.repo, "forks");
    let body = match &p.organization {
        Some(org) => json!({ "organization": org }),
        None => json!({}),
    };
    Ok(client.post(&path, &[], Some(&body)).await?.value)
}

pub async fn list_repository_collaborators(
    client: &ForgejoClient,
    p: &ListRepositoryCollaboratorsParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let mut query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    if let Some(aff) = p.affiliation {
        let v = match aff {
            crate::params::Affiliation::Outside => "outside",
            crate::params::Affiliation::Direct => "direct",
            crate::params::Affiliation::All => "all",
        };
        query.push(("affiliation".to_string(), v.to_string()));
    }
    let path = repo_path(&p.owner, &p.repo, "collaborators");
    let resp = client.get(&path, &query).await?;
    Ok(paged(resp.value, page, per_page, resp.total))
}

pub async fn get_latest_release(
    client: &ForgejoClient,
    p: &GetLatestReleaseParams,
) -> Result<Value, ApiError> {
    let path = repo_path(&p.owner, &p.repo, "releases/latest");
    Ok(client.get(&path, &[]).await?.value)
}

pub async fn list_releases(
    client: &ForgejoClient,
    p: &ListReleasesParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let path = repo_path(&p.owner, &p.repo, "releases");
    let resp = client.get(&path, &query).await?;
    let mut items = resp.value;
    crate::util::project_fields(&mut items, &p.fields);
    Ok(paged(items, page, per_page, resp.total))
}

pub async fn get_release_by_tag(
    client: &ForgejoClient,
    p: &GetReleaseByTagParams,
) -> Result<Value, ApiError> {
    let path = repo_path(
        &p.owner,
        &p.repo,
        &format!("releases/tags/{}", enc_path(&p.tag)),
    );
    Ok(client.get(&path, &[]).await?.value)
}
