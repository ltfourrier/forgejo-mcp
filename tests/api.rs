use forgejo_mcp::client::{ApiError, ForgejoClient};
use forgejo_mcp::params::*;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn client(server: &MockServer) -> ForgejoClient {
    ForgejoClient::new(&server.uri(), "test-token").unwrap()
}

#[tokio::test]
async fn get_me_sends_token_auth_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .and(header("authorization", "token test-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"login": "alice"})))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let v = forgejo_mcp::api::get_me(&c).await.unwrap();
    assert_eq!(v["login"], "alice");
}

#[tokio::test]
async fn api_error_maps_status_and_message() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/issues/99"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"message": "issue not found"})),
        )
        .mount(&server)
        .await;

    let c = client(&server).await;
    let err = forgejo_mcp::api::issues::issue_read(
        &c,
        &IssueReadParams {
            method: IssueReadMethod::Get,
            owner: "a".into(),
            repo: "b".into(),
            issue_number: 99,
            page: None,
            perPage: None,
        },
    )
    .await
    .unwrap_err();
    match err {
        ApiError::Http { status, message } => {
            assert_eq!(status, 404);
            assert_eq!(message, "issue not found");
        }
        other => panic!("unexpected error: {other}"),
    }
}

#[tokio::test]
async fn issue_read_get_hits_issue_endpoint() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/issues/5"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"number": 5, "title": "bug"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let v = forgejo_mcp::api::issues::issue_read(
        &c,
        &IssueReadParams {
            method: IssueReadMethod::Get,
            owner: "acme".into(),
            repo: "infra".into(),
            issue_number: 5,
            page: None,
            perPage: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(v["title"], "bug");
}

#[tokio::test]
async fn issue_read_unsupported_methods_error() {
    let server = MockServer::start().await;
    let c = client(&server).await;
    for m in [IssueReadMethod::GetSubIssues, IssueReadMethod::GetParent] {
        let err = forgejo_mcp::api::issues::issue_read(
            &c,
            &IssueReadParams {
                method: m,
                owner: "a".into(),
                repo: "b".into(),
                issue_number: 1,
                page: None,
                perPage: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("sub-issues"), "{err}");
    }
}

#[tokio::test]
async fn list_issues_maps_state_labels_and_pagination() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/labels"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": 7, "name": "bug"}, {"id": 8, "name": "ui"}
        ])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/issues"))
        .and(query_param("type", "issues"))
        .and(query_param("state", "open"))
        .and(query_param("labels", "7,8"))
        .and(query_param("page", "2"))
        .and(query_param("limit", "10"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!([{"number": 1}, {"number": 2}]))
                .insert_header("x-total-count", "25"),
        )
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::issues::list_issues(
        &c,
        &ListIssuesParams {
            owner: "acme".into(),
            repo: "infra".into(),
            state: Some(ListIssueState::Open),
            labels: Some(vec!["bug".into(), "UI".into()]),
            since: None,
            perPage: Some(10),
            page: Some(2),
            after: None,
            orderBy: None,
            direction: None,
            fields: None,
            field_filters: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["items"].as_array().unwrap().len(), 2);
    assert_eq!(out["pageInfo"]["hasNextPage"], true);
    assert_eq!(out["pageInfo"]["endCursor"], "3");
    assert_eq!(out["pageInfo"]["totalCount"], 25);
}

#[tokio::test]
async fn list_issues_defaults_to_all_states() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/issues"))
        .and(query_param("state", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .expect(1)
        .mount(&server)
        .await;
    let c = client(&server).await;
    let out = forgejo_mcp::api::issues::list_issues(
        &c,
        &ListIssuesParams {
            owner: "a".into(),
            repo: "b".into(),
            state: None,
            labels: None,
            since: None,
            perPage: None,
            page: None,
            after: None,
            orderBy: None,
            direction: None,
            fields: None,
            field_filters: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["pageInfo"]["hasNextPage"], false);
}

#[tokio::test]
async fn add_issue_comment_posts_comment_and_reaction() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/repos/a/b/issues/3/comments"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"id": 100})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/repos/a/b/issues/comments/100/reactions"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"content": "+1"})))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::issues::add_issue_comment(
        &c,
        &AddIssueCommentParams {
            owner: "a".into(),
            repo: "b".into(),
            issue_number: 3,
            body: Some("hello".into()),
            comment_id: None,
            reaction: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["results"][0]["comment"]["id"], 100);

    let out = forgejo_mcp::api::issues::add_issue_comment(
        &c,
        &AddIssueCommentParams {
            owner: "a".into(),
            repo: "b".into(),
            issue_number: 3,
            body: None,
            comment_id: Some(100),
            reaction: Some(Reaction::PlusOne),
        },
    )
    .await
    .unwrap();
    assert_eq!(out["results"][0]["reaction"]["content"], "+1");
}

#[tokio::test]
async fn create_or_update_file_looks_up_sha_and_base64_encodes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/contents/docs/readme.md"))
        .and(query_param("ref", "main"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"sha": "abc123"})))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/v1/repos/a/b/contents/docs/readme.md"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"content": {"sha": "newsha"}})),
        )
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::repo::create_or_update_file(
        &c,
        &CreateOrUpdateFileParams {
            owner: "a".into(),
            repo: "b".into(),
            path: "docs/readme.md".into(),
            content: "# hi\n".into(),
            message: "update readme".into(),
            branch: "main".into(),
            sha: None,
            allow_symlink_write: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["content"]["sha"], "newsha");

    let requests = server.received_requests().await.unwrap();
    let put = requests
        .iter()
        .find(|r| r.method.as_str() == "PUT")
        .expect("PUT request");
    let body: Value = serde_json::from_slice(&put.body).unwrap();
    assert_eq!(body["sha"], "abc123");
    assert_eq!(body["branch"], "main");
    assert_eq!(
        base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            body["content"].as_str().unwrap()
        )
        .unwrap(),
        b"# hi\n"
    );
}

#[tokio::test]
async fn create_or_update_file_without_existing_file_omits_sha() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/contents/new.txt"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({"message": "not found"})))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/v1/repos/a/b/contents/new.txt"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"content": {"sha": "x"}})))
        .mount(&server)
        .await;

    let c = client(&server).await;
    let _ = forgejo_mcp::api::repo::create_or_update_file(
        &c,
        &CreateOrUpdateFileParams {
            owner: "a".into(),
            repo: "b".into(),
            path: "new.txt".into(),
            content: "data".into(),
            message: "add".into(),
            branch: "main".into(),
            sha: None,
            allow_symlink_write: None,
        },
    )
    .await
    .unwrap();

    let requests = server.received_requests().await.unwrap();
    let put = requests
        .iter()
        .find(|r| r.method.as_str() == "PUT")
        .unwrap();
    let body: Value = serde_json::from_slice(&put.body).unwrap();
    assert!(body.get("sha").is_none());
}

#[tokio::test]
async fn delete_file_fetches_sha_then_deletes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/contents/old.txt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"sha": "deadbeef"})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v1/repos/a/b/contents/old.txt"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"commit": {"sha": "c0ffee"}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::repo::delete_file(
        &c,
        &DeleteFileParams {
            owner: "a".into(),
            repo: "b".into(),
            path: "old.txt".into(),
            message: "remove".into(),
            branch: "main".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(out["commit"]["sha"], "c0ffee");

    let requests = server.received_requests().await.unwrap();
    let del = requests
        .iter()
        .find(|r| r.method.as_str() == "DELETE")
        .unwrap();
    let body: Value = serde_json::from_slice(&del.body).unwrap();
    assert_eq!(body["sha"], "deadbeef");
    assert_eq!(body["message"], "remove");
}

#[tokio::test]
async fn search_repositories_unwraps_data_field() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/search"))
        .and(query_param("q", "forgejo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "ok": true, "data": [{"full_name": "forgejo/forgejo"}], "total_count": 1
        })))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::search::search_repositories(
        &c,
        &SearchRepositoriesParams {
            query: "forgejo".into(),
            sort: None,
            order: None,
            page: None,
            perPage: None,
            minimal_output: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["items"][0]["full_name"], "forgejo/forgejo");
    assert_eq!(out["pageInfo"]["totalCount"], 1);
}

#[tokio::test]
async fn search_issues_scoped_to_repo_uses_type_qualifier() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/issues"))
        .and(query_param("type", "issues"))
        .and(query_param("q", "login fails"))
        .and(query_param("state", "open"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{"number": 9}])))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::search::search_issues(
        &c,
        &SearchIssuesParams {
            query: "login fails state:open".into(),
            owner: Some("acme".into()),
            repo: Some("infra".into()),
            page: None,
            perPage: None,
            sort: None,
            order: None,
            fields: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["items"][0]["number"], 9);
}

#[tokio::test]
async fn search_pull_requests_global_uses_repos_issues_search() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/issues/search"))
        .and(query_param("type", "pulls"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{"number": 2}])))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::search::search_pull_requests(
        &c,
        &SearchPullRequestsParams {
            query: "fix".into(),
            owner: None,
            repo: None,
            page: None,
            perPage: None,
            sort: None,
            order: None,
            fields: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["items"][0]["number"], 2);
}

#[tokio::test]
async fn merge_pull_request_maps_style_and_sha() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/repos/a/b/pulls/4/merge"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"merged": true, "sha": "m"})))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::pulls::merge_pull_request(
        &c,
        &MergePullRequestParams {
            owner: "a".into(),
            repo: "b".into(),
            pullNumber: 4,
            merge_method: Some(MergeMethod::Squash),
            commit_title: Some("t".into()),
            commit_message: None,
            expectedHeadSha: Some("abc".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(out["merged"], true);

    let requests = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(
        &requests
            .iter()
            .find(|r| r.method.as_str() == "POST")
            .unwrap()
            .body,
    )
    .unwrap();
    assert_eq!(body["style"], "squash");
    assert_eq!(body["head_commit_id"], "abc");
    assert_eq!(body["merge_title_field"], "t");
}

#[tokio::test]
async fn pull_request_review_write_maps_events() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/repos/a/b/pulls/4/reviews"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"id": 1})))
        .expect(3)
        .mount(&server)
        .await;

    let c = client(&server).await;
    for (event, expected) in [
        (ReviewEvent::Approve, "APPROVED"),
        (ReviewEvent::RequestChanges, "REJECTED"),
        (ReviewEvent::Comment, "COMMENT"),
    ] {
        let _ = forgejo_mcp::api::pulls::pull_request_review_write(
            &c,
            &PullRequestReviewWriteParams {
                method: ReviewWriteMethod::Create,
                owner: "a".into(),
                repo: "b".into(),
                pullNumber: 4,
                event: Some(event),
                body: Some("looks good".into()),
                commitID: None,
                threadId: None,
                resolutionReason: None,
            },
        )
        .await
        .unwrap();
        let requests = server.received_requests().await.unwrap();
        let body: Value = serde_json::from_slice(&requests.last().unwrap().body).unwrap();
        assert_eq!(body["event"], expected);
    }

    let err = forgejo_mcp::api::pulls::pull_request_review_write(
        &c,
        &PullRequestReviewWriteParams {
            method: ReviewWriteMethod::SubmitPending,
            owner: "a".into(),
            repo: "b".into(),
            pullNumber: 4,
            event: None,
            body: None,
            commitID: None,
            threadId: None,
            resolutionReason: None,
        },
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("pending reviews"));
}

#[tokio::test]
async fn get_file_contents_decodes_base64_file() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/a/b/contents/hello.txt"))
        .and(query_param("ref", "v1.0.0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "type": "file",
            "encoding": "base64",
            "content": "aGVsbG8gd29ybGQ=",
            "sha": "s1"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::repo::get_file_contents(
        &c,
        &GetFileContentsParams {
            owner: "a".into(),
            repo: "b".into(),
            path: Some("hello.txt".into()),
            ref_: Some("refs/tags/v1.0.0".into()),
            sha: None,
            fields: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(out["decoded_content"], "hello world");
}

#[tokio::test]
async fn get_teams_and_members() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user/teams"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{"name": "devs", "id": 3}])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/orgs/acme/teams/devs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": 3, "name": "devs"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/teams/3/members"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{"login": "alice"}])))
        .expect(1)
        .mount(&server)
        .await;

    let c = client(&server).await;
    let teams = forgejo_mcp::api::orgs::get_teams(&c, None).await.unwrap();
    assert_eq!(teams["items"][0]["name"], "devs");
    let members = forgejo_mcp::api::orgs::get_team_members(&c, "acme", "devs")
        .await
        .unwrap();
    assert_eq!(members["members"]["items"][0]["login"], "alice");
}

#[tokio::test]
async fn search_commits_filters_client_side() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/commits"))
        .and(query_param("page", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"sha": "aaa111", "commit": {"message": "fix: panic on startup", "author": {"name": "Alice", "email": "a@x.io"}}, "author": {"login": "alice"}, "parents": [{"sha": "p1"}, {"sha": "p2"}]},
            {"sha": "bbb222", "commit": {"message": "chore: bump deps", "author": {"name": "Bob", "email": "b@x.io"}}, "author": {"login": "bob"}, "parents": [{"sha": "p1"}]}
        ])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/repos/acme/infra/commits"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&server)
        .await;

    let c = client(&server).await;
    let out = forgejo_mcp::api::search::search_commits(
        &c,
        &SearchCommitsParams {
            query: "repo:acme/infra panic author:alice merge:true".into(),
            sort: None,
            order: None,
            page: None,
            perPage: None,
        },
    )
    .await
    .unwrap();
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["sha"], "aaa111");
    assert_eq!(items[0]["repository"]["full_name"], "acme/infra");
}

#[tokio::test]
async fn secret_scan_via_lib() {
    let out = forgejo_mcp::secrets::scan(&[
        "key = \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\"".to_string()
    ]);
    assert_eq!(out["findings"].as_array().unwrap().len(), 1);
    assert_eq!(out["findings"][0]["pattern"], "github-token");
}
