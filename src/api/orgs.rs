use crate::client::{ApiError, ForgejoClient};
use crate::util::{enc_path, paged, q, resolve_page};
use serde_json::{Value, json};

pub async fn get_teams(client: &ForgejoClient, user: Option<&str>) -> Result<Value, ApiError> {
    let path = match user {
        Some(u) => format!("users/{}/teams", enc_path(u)),
        None => "user/teams".to_string(),
    };
    let query = q(vec![("page", "1".to_string()), ("limit", "50".to_string())]);
    let resp = client.get(&path, &query).await?;
    Ok(paged(resp.value, 1, 50, resp.total))
}

pub async fn get_team_members(
    client: &ForgejoClient,
    org: &str,
    team_slug: &str,
) -> Result<Value, ApiError> {
    let team_path = format!("orgs/{}/teams/{}", enc_path(org), enc_path(team_slug));
    let team = client.get(&team_path, &[]).await?.value;
    let id = team
        .get("id")
        .and_then(|i| i.as_i64())
        .ok_or_else(|| ApiError::BadRequest("team has no id".into()))?;
    let (page, per_page) = resolve_page(None, None, Some(50));
    let query = q(vec![
        ("page", page.to_string()),
        ("limit", per_page.to_string()),
    ]);
    let members_path = format!("teams/{id}/members");
    let resp = client.get(&members_path, &query).await?;
    Ok(json!({
        "team": team,
        "members": paged(resp.value, page, per_page, resp.total),
    }))
}
