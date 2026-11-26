use crate::client::{ApiError, ForgejoClient};
use crate::params::{
    Order, SearchCommitsParams, SearchIssuesParams, SearchPullRequestsParams,
    SearchRepositoriesParams, SearchUsersParams,
};
use crate::query::{CommitQuery, CommitSearchRepo};
use crate::util::{paged, project_fields, q, repo_path, resolve_page};
use serde_json::{Value, json};

fn order_str(order: Option<Order>) -> Option<String> {
    order.map(|o| match o {
        Order::Asc => "asc".to_string(),
        Order::Desc => "desc".to_string(),
    })
}

pub async fn search_repositories(
    client: &ForgejoClient,
    p: &SearchRepositoriesParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let mut query = q(vec![
        ("q", p.query.clone()),
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    if let Some(sort) = p.sort {
        let s = match sort {
            crate::params::RepoSearchSort::Stars => "stars",
            crate::params::RepoSearchSort::Forks => "forks",
            crate::params::RepoSearchSort::Updated => "recentupdate",
            crate::params::RepoSearchSort::HelpWantedIssues => "recentupdate",
        };
        query.push(("sort".to_string(), s.to_string()));
    }
    if let Some(o) = order_str(p.order) {
        query.push(("order".to_string(), o));
    }
    let resp = client.get("repos/search", &query).await?;
    let items = resp
        .value
        .get("data")
        .cloned()
        .unwrap_or_else(|| resp.value.clone());
    let total = resp
        .value
        .get("total_count")
        .and_then(|t| t.as_u64())
        .or(resp.total);
    let out = paged(items, page, per_page, total);
    Ok(out)
}

pub async fn search_users(
    client: &ForgejoClient,
    p: &SearchUsersParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let query = q(vec![
        ("q", p.query.clone()),
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let resp = client.get("users/search", &query).await?;
    let items = resp
        .value
        .get("data")
        .cloned()
        .unwrap_or_else(|| resp.value.clone());
    let total = resp
        .value
        .get("total_count")
        .and_then(|t| t.as_u64())
        .or(resp.total);
    let mut out = paged(items, page, per_page, total);
    if p.sort.is_some() {
        out.as_object_mut().unwrap().insert(
            "warnings".to_string(),
            json!(["the Forgejo user search endpoint does not support server-side sorting; 'sort' was ignored"]),
        );
    }
    Ok(out)
}

fn extract_state(query: &str) -> (String, Option<String>) {
    let mut terms = Vec::new();
    let mut state = None;
    for tok in query.split_whitespace() {
        if let Some(rest) = tok.strip_prefix("state:") {
            let s = rest.to_lowercase();
            if s == "open" || s == "closed" || s == "all" {
                state = Some(s);
                continue;
            }
        }
        terms.push(tok.to_string());
    }
    (terms.join(" "), state)
}

fn issue_sort(sort: Option<&str>, order: Option<Order>) -> Option<String> {
    let desc = matches!(order, Some(Order::Desc) | None);
    sort.and_then(|s| match s {
        "created" => Some(if desc { "newest" } else { "oldest" }.to_string()),
        "updated" => Some(if desc { "recentupdate" } else { "leastupdate" }.to_string()),
        "comments" => Some(if desc { "mostcomment" } else { "leastcomment" }.to_string()),
        _ => None,
    })
}

struct IssueSearch<'a> {
    query: &'a str,
    owner: Option<&'a str>,
    repo: Option<&'a str>,
    ty: &'a str,
    page: u64,
    per_page: u64,
    sort: Option<&'a str>,
    order: Option<Order>,
}

async fn search_issues_or_prs(
    client: &ForgejoClient,
    s: &IssueSearch<'_>,
) -> Result<Value, ApiError> {
    let (query_string, state) = extract_state(s.query);
    let mut query_params = q(vec![
        ("q", query_string),
        ("type", s.ty.to_string()),
        ("page", s.page.to_string()),
        ("limit", s.per_page.to_string()),
    ]);
    query_params.push(("state".to_string(), state.unwrap_or_else(|| "all".into())));
    if let Some(sort) = issue_sort(s.sort, s.order) {
        query_params.push(("sort".to_string(), sort));
    }
    let path = match (s.owner, s.repo) {
        (Some(o), Some(r)) => repo_path(o, r, "issues"),
        _ => "repos/issues/search".to_string(),
    };
    let resp = client.get(&path, &query_params).await?;
    Ok(paged(resp.value, s.page, s.per_page, resp.total))
}

pub async fn search_issues(
    client: &ForgejoClient,
    p: &SearchIssuesParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let mut out = search_issues_or_prs(
        client,
        &IssueSearch {
            query: &p.query,
            owner: p.owner.as_deref(),
            repo: p.repo.as_deref(),
            ty: "issues",
            page,
            per_page,
            sort: p.sort.as_deref(),
            order: p.order,
        },
    )
    .await?;
    project_fields(&mut out["items"], &p.fields);
    Ok(out)
}

pub async fn search_pull_requests(
    client: &ForgejoClient,
    p: &SearchPullRequestsParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let mut out = search_issues_or_prs(
        client,
        &IssueSearch {
            query: &p.query,
            owner: p.owner.as_deref(),
            repo: p.repo.as_deref(),
            ty: "pulls",
            page,
            per_page,
            sort: p.sort.as_deref(),
            order: p.order,
        },
    )
    .await?;
    project_fields(&mut out["items"], &p.fields);
    Ok(out)
}

pub async fn search_commits(
    client: &ForgejoClient,
    p: &SearchCommitsParams,
) -> Result<Value, ApiError> {
    let (page, per_page) = resolve_page(p.page, None, p.perPage);
    let parsed = CommitQuery::parse(&p.query);

    let mut repos: Vec<CommitSearchRepo> = Vec::new();
    for r in &parsed.repos {
        let (owner, repo) = r.split_once('/').ok_or_else(|| {
            ApiError::BadRequest(format!(
                "invalid repo: qualifier '{r}' (expected owner/repo)"
            ))
        })?;
        repos.push(CommitSearchRepo {
            owner: owner.to_string(),
            repo: repo.to_string(),
        });
    }
    if repos.is_empty() {
        let cap = 25usize;
        // org: / user: qualifiers list that account's repos
        for org in &parsed.orgs {
            let path = format!("orgs/{}/repos", crate::util::enc_path(org));
            let query = q(vec![("limit", "50".to_string())]);
            if let Ok(resp) = client.get(&path, &query).await {
                for r in resp.value.as_array().cloned().unwrap_or_default() {
                    if repos.len() >= cap {
                        break;
                    }
                    if let (Some(o), Some(n)) = (
                        r.pointer("/owner/login").and_then(|v| v.as_str()),
                        r.get("name").and_then(|v| v.as_str()),
                    ) {
                        repos.push(CommitSearchRepo {
                            owner: o.to_string(),
                            repo: n.to_string(),
                        });
                    }
                }
            }
        }
        for user in &parsed.users {
            let path = format!("users/{}/repos", crate::util::enc_path(user));
            let query = q(vec![("limit", "50".to_string())]);
            if let Ok(resp) = client.get(&path, &query).await {
                for r in resp.value.as_array().cloned().unwrap_or_default() {
                    if repos.len() >= cap {
                        break;
                    }
                    if let (Some(o), Some(n)) = (
                        r.pointer("/owner/login").and_then(|v| v.as_str()),
                        r.get("name").and_then(|v| v.as_str()),
                    ) {
                        repos.push(CommitSearchRepo {
                            owner: o.to_string(),
                            repo: n.to_string(),
                        });
                    }
                }
            }
        }
        if repos.is_empty() && parsed.orgs.is_empty() && parsed.users.is_empty() {
            let query = q(vec![("limit", "50".to_string())]);
            if let Ok(resp) = client.get("user/repos", &query).await {
                for r in resp.value.as_array().cloned().unwrap_or_default() {
                    if repos.len() >= cap {
                        break;
                    }
                    if let (Some(o), Some(n)) = (
                        r.pointer("/owner/login").and_then(|v| v.as_str()),
                        r.get("name").and_then(|v| v.as_str()),
                    ) {
                        repos.push(CommitSearchRepo {
                            owner: o.to_string(),
                            repo: n.to_string(),
                        });
                    }
                }
            }
        }
    }
    if repos.is_empty() {
        return Err(ApiError::BadRequest(
            "no repositories to search: use a repo:owner/repo, org: or user: qualifier, or rely on the authenticated user's repositories".into(),
        ));
    }

    let mut matches: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for r in &repos {
        if matches.len() as u64 >= per_page * 10 {
            break;
        }
        let path = repo_path(&r.owner, &r.repo, "commits");
        let mut cpage = 1u64;
        loop {
            let query = q(vec![
                ("page", cpage.to_string()),
                ("limit", "100".to_string()),
            ]);
            let resp = match client.get(&path, &query).await {
                Ok(r) => r,
                Err(_) => break,
            };
            let arr = resp.value.as_array().cloned().unwrap_or_default();
            if arr.is_empty() {
                break;
            }
            for c in arr {
                let sha = c
                    .get("sha")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                if !seen.insert(sha) {
                    continue;
                }
                if parsed.matches(&c) {
                    let mut item = c;
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert(
                            "repository".to_string(),
                            json!({"full_name": format!("{}/{}", r.owner, r.repo)}),
                        );
                    }
                    matches.push(item);
                    if matches.len() as u64 >= per_page * 10 {
                        break;
                    }
                }
            }
            if cpage >= 5 {
                break;
            }
            cpage += 1;
        }
    }

    if let Some(sort) = p.sort {
        let key = match sort {
            crate::params::CommitSearchSort::AuthorDate => "/commit/author/date",
            crate::params::CommitSearchSort::CommitterDate => "/commit/committer/date",
        };
        let desc = matches!(p.order, Some(Order::Desc) | None);
        matches.sort_by(|a, b| {
            let av = a.pointer(key).and_then(|v| v.as_str()).unwrap_or("");
            let bv = b.pointer(key).and_then(|v| v.as_str()).unwrap_or("");
            if desc { bv.cmp(av) } else { av.cmp(bv) }
        });
    }

    let total = matches.len() as u64;
    let start = ((page - 1) * per_page) as usize;
    let end = ((start as u64 + per_page) as usize).min(matches.len());
    let items: Value = if start < matches.len() {
        json!(matches[start..end].to_vec())
    } else {
        json!([])
    };
    let mut out = paged(items, page, per_page, Some(total));
    out.as_object_mut().unwrap().insert(
        "note".to_string(),
        json!("Forgejo's API has no commit search endpoint; results are approximated client-side by scanning up to 5 pages x 100 commits of each scoped repository's default branch."),
    );
    Ok(out)
}
