//! CI tools: commit statuses and Forgejo Actions runs and logs.

use rmcp::{
    ErrorData, RoleServer, handler::server::wrapper::Parameters, model::CallToolResult,
    service::RequestContext, tool, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{MAX_PAGES, PAGE_SIZE, pick};
use crate::{
    forgejo::{self, ApiError, repo_path, segment},
    server::{ForgejoServer, respond},
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CommitStatusParams {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Commit SHA (preferred, e.g. a pull request's head SHA), branch or tag.
    #[serde(rename = "ref")]
    pub git_ref: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListActionRuns {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Only runs for this commit SHA (full SHA).
    pub commit_sha: Option<String>,
    /// Only the run with this number: the number in a run's web URL
    /// (`.../actions/runs/<number>`), e.g. from a commit status `target_url`.
    pub run_number: Option<u64>,
    /// Only runs with this status, e.g. `failure`, `running`, `success`.
    pub status: Option<String>,
    /// Maximum number of runs, newest first. Default 20, at most 50.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RunLogs {
    /// Owner of the repository (user or organization).
    pub owner: String,
    /// Name of the repository.
    pub repo: String,
    /// Run `id`, as returned by list_action_runs (not the run number).
    pub run_id: u64,
    /// Only this job. By default, every failed or cancelled job of the run.
    pub job_id: Option<u64>,
    /// Include jobs that did not fail. Default false.
    #[serde(default)]
    pub all_jobs: bool,
    /// Lines to return from the end of each job's log. Default 200, at most 5000.
    pub tail_lines: Option<usize>,
}

#[tool_router(router = ci_tools, vis = "pub(crate)")]
impl ForgejoServer {
    #[tool(
        description = "Get the combined CI status of a commit (`success`, `pending`, \
                       `failure`, `error`, ...) and each individual check with its link. \
                       Use a pull request's head SHA.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_commit_status(
        &self,
        Parameters(p): Parameters<CommitStatusParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(get_commit_status(&client, &p).await))
    }

    #[tool(
        description = "List Forgejo Actions workflow runs, newest first, e.g. the runs for a \
                       commit. Returns each run's `id`, needed by get_action_run_logs.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn list_action_runs(
        &self,
        Parameters(p): Parameters<ListActionRuns>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(list_action_runs(&client, p).await))
    }

    #[tool(
        description = "Get the jobs of a Forgejo Actions run and the end of the logs of its \
                       failed jobs (or of one job, or of all jobs). Needs Forgejo 16 or newer.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_action_run_logs(
        &self,
        Parameters(p): Parameters<RunLogs>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let client = self.client(&ctx)?;
        Ok(respond(get_action_run_logs(&client, p).await))
    }
}

async fn get_commit_status(
    client: &forgejo::Client,
    p: &CommitStatusParams,
) -> Result<Value, ApiError> {
    let path = repo_path(
        &p.owner,
        &p.repo,
        &format!("commits/{}/status", segment(&p.git_ref)?),
    )?;
    let mut combined = Value::Null;
    let mut statuses = Vec::new();
    for page in 1..=MAX_PAGES {
        let query = [("page", page.to_string()), ("limit", PAGE_SIZE.to_string())];
        let mut batch: Value = client.get_query(&path, &query).await?;
        let entries = match batch.get_mut("statuses").map(Value::take) {
            Some(Value::Array(entries)) => entries,
            _ => Vec::new(),
        };
        let last_page = entries.len() < PAGE_SIZE as usize;
        statuses.extend(entries);
        combined = batch;
        let total = combined["total_count"].as_u64().unwrap_or(0) as usize;
        if last_page || statuses.len() >= total {
            break;
        }
    }
    let checks: Vec<Value> = statuses
        .iter()
        .map(|s| {
            let mut out = pick(s, &["context", "description", "target_url", "updated_at"]);
            out.insert("state".into(), s["status"].clone());
            Value::Object(out)
        })
        .collect();
    // Forgejo reports an empty state when no check has reported yet.
    let state = match combined["state"].as_str() {
        Some(s) if !s.is_empty() => s,
        _ if checks.is_empty() => "none",
        _ => "pending",
    };
    Ok(json!({
        "sha": combined["sha"],
        "state": state,
        "total_count": checks.len(),
        "statuses": checks,
    }))
}

async fn list_action_runs(client: &forgejo::Client, p: ListActionRuns) -> Result<Value, ApiError> {
    let limit = p.limit.unwrap_or(20).clamp(1, 50);
    let mut query = vec![("page", "1".to_owned()), ("limit", limit.to_string())];
    if let Some(sha) = p.commit_sha {
        query.push(("head_sha", sha));
    }
    if let Some(n) = p.run_number {
        query.push(("run_number", n.to_string()));
    }
    if let Some(status) = p.status {
        query.push(("status", status));
    }
    let list: Value = client
        .get_query(&repo_path(&p.owner, &p.repo, "actions/runs")?, &query)
        .await?;
    let runs: Vec<Value> = list["workflow_runs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let mut out = pick(
                r,
                &[
                    "id",
                    "title",
                    "status",
                    "event",
                    "commit_sha",
                    "html_url",
                    "created",
                    "started",
                    "stopped",
                ],
            );
            out.extend(rename(
                r,
                &[
                    ("index_in_repo", "run_number"),
                    ("workflow_id", "workflow"),
                    ("prettyref", "ref"),
                ],
            ));
            Value::Object(out)
        })
        .collect();
    Ok(json!({ "total_count": list["total_count"], "runs": runs }))
}

fn rename(value: &Value, pairs: &[(&str, &str)]) -> serde_json::Map<String, Value> {
    pairs
        .iter()
        .filter_map(|(from, to)| match value.get(*from) {
            None | Some(Value::Null) => None,
            Some(v) => Some(((*to).to_owned(), v.clone())),
        })
        .collect()
}

/// Statuses of a job worth showing the log of by default.
const FAILED: [&str; 2] = ["failure", "cancelled"];
/// Statuses of a job that has no log yet, or never will.
const NO_LOG: [&str; 3] = ["waiting", "blocked", "skipped"];
/// Upper bound on logs fetched by one call.
const MAX_LOGS: usize = 10;

async fn get_action_run_logs(client: &forgejo::Client, p: RunLogs) -> Result<Value, ApiError> {
    let tail = p.tail_lines.unwrap_or(200).clamp(1, 5000);
    let jobs_path = repo_path(
        &p.owner,
        &p.repo,
        &format!("actions/runs/{}/jobs", p.run_id),
    )?;
    let jobs: Vec<Value> = client.get(&jobs_path).await.map_err(needs_v16)?;
    let summary: Vec<Value> = jobs
        .iter()
        .map(|j| Value::Object(pick(j, &["id", "name", "status", "attempt"])))
        .collect();

    let selected: Vec<&Value> = jobs
        .iter()
        .filter(|j| {
            let status = j["status"].as_str().unwrap_or_default();
            match p.job_id {
                Some(id) => j["id"].as_u64() == Some(id),
                None if p.all_jobs => !NO_LOG.contains(&status),
                None => FAILED.contains(&status),
            }
        })
        .collect();
    if let Some(id) = p.job_id
        && selected.is_empty()
    {
        return Err(ApiError::InvalidArgument(format!(
            "run {} has no job {id}",
            p.run_id
        )));
    }

    let mut logs = Vec::new();
    for job in selected.iter().take(MAX_LOGS) {
        let id = job["id"].as_u64().unwrap_or_default();
        let path = repo_path(&p.owner, &p.repo, &format!("actions/jobs/{id}/logs"))?;
        let text = client.get_text(&path).await.map_err(needs_v16)?;
        let (log, total_lines) = last_lines(&text, tail);
        logs.push(json!({
            "job_id": id,
            "name": job["name"],
            "status": job["status"],
            "total_lines": total_lines,
            "truncated": total_lines > tail,
            "log": log,
        }));
    }

    let mut out = json!({ "run_id": p.run_id, "jobs": summary, "logs": logs });
    if selected.len() > MAX_LOGS {
        out["note"] = format!(
            "{} jobs matched; only the first {MAX_LOGS} logs are included, pass job_id for the others",
            selected.len()
        )
        .into();
    } else if selected.is_empty() {
        out["note"] = "no job failed; pass all_jobs or job_id to get other logs".into();
    }
    Ok(out)
}

/// The last `n` lines of `text`, and its total line count.
fn last_lines(text: &str, n: usize) -> (String, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    (lines[start..].join("\n"), lines.len())
}

/// Forgejo versions before 16 have no job or log endpoints and answer 404.
fn needs_v16(err: ApiError) -> ApiError {
    match err {
        ApiError::Status { status, message } if status == reqwest::StatusCode::NOT_FOUND => {
            ApiError::Status {
                status,
                message: format!(
                    "{message} (check the run and job ids; Actions job logs also need Forgejo 16 or newer)"
                ),
            }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_lines_keeps_the_end() {
        assert_eq!(last_lines("a\nb\nc\n", 2), ("b\nc".into(), 3));
        assert_eq!(last_lines("a\nb", 5), ("a\nb".into(), 2));
        assert_eq!(last_lines("", 5), (String::new(), 0));
    }
}
