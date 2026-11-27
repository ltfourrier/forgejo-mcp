# forgejo-mcp

An MCP (Model Context Protocol) server written in Rust that exposes a
[Forgejo](https://forgejo.org) instance's `/api/v1` REST API with **the same tool
surface as the GitHub MCP connector** (`github_app_*`), so agents can use Forgejo
exactly the way they use GitHub.

- Transport: **stdio** (newline-delimited JSON-RPC, the default) or **streamable
  HTTP** (`--transport http`), both via the official
  [`rmcp`](https://crates.io/crates/rmcp) Rust SDK.
- API client: a thin `reqwest`-based client over Forgejo's Gitea-compatible REST API.
- 45 tools, same names and same parameter names as the GitHub connector's tools
  (`get_me`, `issue_read`, `pull_request_read`, `search_repositories`, ...).
- Configuration from CLI flags, environment variables, or a TOML config file
  (see [Configuration](#configuration)).

## Build & run

```sh
cargo build --release

./target/release/forgejo-mcp \
  --url https://forge.example.org \   # or FORGEJO_URL (default: https://codeberg.org)
  --token "<personal access token>"   # or FORGEJO_TOKEN / FORGEJO_ACCESS_TOKEN
```

`--url` is the instance base URL; `/api/v1` is appended automatically (a URL that
already ends in `/api/v1` is accepted as-is). The token is sent as
`Authorization: token <token>`, the Forgejo convention. Grant the token the
scopes you need (`read:repository`, `write:repository`, `read:issue`,
`write:issue`, `read:user`, ...).

## Configuration

Every setting can come from a CLI flag, an environment variable, or a TOML config
file. Precedence (highest wins): **CLI flag > environment variable > config file >
built-in default**. A missing token is an error (exit code 2) unless one is provided
via `--token`, `FORGEJO_TOKEN`, `FORGEJO_ACCESS_TOKEN`, or `token` in the file.

### Config file

Pass `--config path/to/file.toml` (or set `FORGEJO_CONFIG`). Without it, the server
optionally loads `./forgejo-mcp.toml` and then
`$XDG_CONFIG_HOME/forgejo-mcp/config.toml` (or `~/.config/forgejo-mcp/config.toml`)
if present. Example — handy for local development:

```toml
url = "https://forge.example.org"
# token = "..."              # prefer FORGEJO_TOKEN so the token is not written to disk
transport = "http"           # "stdio" (default) or "http"

[http]
bind = "127.0.0.1:8000"      # host:port; 127.0.0.1 keeps it local
path = "/mcp"                # endpoint path
stateless = false            # true: no sessions (NeverSessionManager)
json_response = false        # true: answer POSTs with application/json when possible
sse_keep_alive_secs = 15     # SSE ping interval in seconds; 0 disables
max_request_body_bytes = 4194304
allowed_hosts = "example.org, example.org:8443"  # rmcp only accepts loopback Host
                                                 # headers by default; set this when
                                                 # serving behind a reverse proxy
```

Unknown keys are rejected, so typos fail fast. If a token is found in the file, a
warning is printed suggesting `FORGEJO_TOKEN` instead.

### Environment variables

Prefix `FORGEJO_`; use `__` to nest keys:

| Variable | CLI flag | Default |
| --- | --- | --- |
| `FORGEJO_URL` | `--url` | `https://codeberg.org` |
| `FORGEJO_TOKEN` (or `FORGEJO_ACCESS_TOKEN`) | `--token` | — (required) |
| `FORGEJO_CONFIG` | `--config` | auto-discovery |
| `FORGEJO_TRANSPORT` | `--transport` | `stdio` |
| `FORGEJO_HTTP__BIND` | `--http-bind` | `127.0.0.1:8000` |
| `FORGEJO_HTTP__PATH` | `--http-path` | `/mcp` |
| `FORGEJO_HTTP__STATELESS` | — | `false` |
| `FORGEJO_HTTP__JSON_RESPONSE` | — | `false` |
| `FORGEJO_HTTP__SSE_KEEP_ALIVE_SECS` | — | `15` (`0` disables) |
| `FORGEJO_HTTP__MAX_REQUEST_BODY_BYTES` | — | `4194304` |
| `FORGEJO_HTTP__ALLOWED_HOSTS` | — | loopback only |

### MCP client configuration (stdio, default)

```json
{
  "mcpServers": {
    "forgejo": {
      "command": "/path/to/forgejo-mcp",
      "args": ["--url", "https://forge.example.org"],
      "env": { "FORGEJO_TOKEN": "<personal access token>" }
    }
  }
}
```

### MCP client configuration (streamable HTTP)

Run `forgejo-mcp --transport http --http-bind 127.0.0.1:8000` (or set
`FORGEJO_TRANSPORT=http` / `transport = "http"` in the config file). The endpoint is
`http://127.0.0.1:8000/mcp` and a `GET /healthz` returns `ok`:

```json
{
  "mcpServers": {
    "forgejo": {
      "type": "http",
      "url": "http://127.0.0.1:8000/mcp",
      "env": { "FORGEJO_TOKEN": "<personal access token>" }
    }
  }
}
```

The HTTP transport binds to loopback by default and rmcp only accepts loopback
`Host` headers unless `http.allowed_hosts` is set. The server holds a single Forgejo
token and the streamable HTTP transport has no authentication of its own — to expose
it beyond localhost, put it behind a reverse proxy with TLS (and your own auth
layer), and set `allowed_hosts` to your public hostnames.

Logs go to stderr (`RUST_LOG=debug` for request-level logging); stdout carries only
MCP traffic. In HTTP mode the bound URL is also printed to stderr as
`forgejo-mcp listening on http://<addr><path>` (use port `0` to get a free port).

## Tools

All 45 tools of the GitHub connector are exposed with identical names and input
parameters. Read/list/search results are returned as JSON text; list tools return
`{"items": [...], "pageInfo": {...}}` where `pageInfo.endCursor` is passed back as
the `after` cursor for the next page (Forgejo paginates by page number).

| Tool | Forgejo API used |
| --- | --- |
| `get_me` | `GET /user` |
| `issue_read` | `GET /repos/{o}/{r}/issues/{n}`, `.../comments`, `.../labels` |
| `issue_write` | `POST /repos/{o}/{r}/issues`, `PATCH .../issues/{n}` |
| `list_issues` | `GET /repos/{o}/{r}/issues?type=issues` |
| `add_issue_comment` | `POST .../issues/{n}/comments`, `.../reactions`, `.../issues/comments/{id}/reactions` |
| `update_issue_comment` | `PATCH .../issues/comments/{id}` |
| `pull_request_read` | `GET .../pulls/{n}`, `.diff`, `.../files`, `.../commits`, `.../reviews`, `.../comments`, `GET .../commits/{sha}/status[es]` |
| `list_pull_requests` | `GET /repos/{o}/{r}/pulls` (base/head filtered client-side) |
| `create_pull_request` | `POST .../pulls`, `POST .../pulls/{n}/requested_reviewers` |
| `update_pull_request` | `PATCH .../pulls/{n}`, requested_reviewers |
| `merge_pull_request` | `POST .../pulls/{n}/merge` (merge/squash/rebase styles) |
| `update_pull_request_branch` | `POST .../pulls/{n}/update` |
| `pull_request_review_write` | `POST .../pulls/{n}/reviews` (APPROVE / REJECTED / COMMENT) |
| `add_reply_to_pull_request_comment` | reactions: `POST .../pulls/comments/{id}/reactions`; replies: conversation comment quoting the review comment |
| `create_or_update_file` | `PUT .../contents/{path}` (SHA looked up automatically if omitted) |
| `push_files` | sequential `PUT .../contents/{path}` per file |
| `delete_file` | `DELETE .../contents/{path}` (SHA looked up automatically) |
| `get_file_contents` | `GET .../contents/{path}` (+ `decoded_content` for files) |
| `create_branch` / `list_branches` | `POST/GET .../branches` |
| `list_tags` / `get_tag` | `GET .../tags`, `GET .../git/refs/tags/{tag}` (+ `.../git/tags/{sha}`) |
| `get_commit` / `list_commits` | `GET .../git/commits/{sha}`, `GET .../commits` |
| `create_repository` / `fork_repository` | `POST /user/repos` or `/orgs/{org}/repos`, `POST .../forks` |
| `list_repository_collaborators` | `GET .../collaborators` |
| `get_label` | `GET .../labels/{name}` |
| `get_teams` / `get_team_members` | `GET /user/teams` (or `/users/{u}/teams`), `GET /orgs/{org}/teams/{slug}` + `GET /teams/{id}/members` |
| `get_latest_release` / `list_releases` / `get_release_by_tag` | `GET .../releases/latest`, `.../releases`, `.../releases/tags/{tag}` |
| `search_repositories` | `GET /repos/search` (returns `data` → unwrapped to `items`) |
| `search_users` | `GET /users/search` |
| `search_issues` / `search_pull_requests` | `GET /repos/{o}/{r}/issues?q=...&type=...` or global `GET /repos/issues/search` |
| `search_commits` | no API endpoint — approximated client-side over scoped repos' default branch (`repo:`/`org:`/`user:`, `author:`, `hash:`, `merge:`, message terms) |
| `run_secret_scanning` | local regex scan of provided content (matches redacted) |

### GitHub-only features (exposed for compatibility, return an explicit error)

`request_copilot_review`, `add_comment_to_pending_review`,
`pull_request_review_write` with `submit_pending`/`delete_pending`/`resolve_thread`/`unresolve_thread`,
`list_issue_types`, `list_issue_fields`, `sub_issue_write`, `search_code`, and
`issue_read` with `get_sub_issues`/`get_parent`. Forgejo has no Copilot, no
pending reviews/threads, no Projects issue fields/types, no sub-issues, and its
API v1 has no code-search endpoint.

## Differences vs the GitHub connector (by design)

- **Labels & milestones by ID**: Forgejo's issue API expects label/milestone IDs.
  `labels` given as names are resolved to IDs automatically; `milestone` is a
  milestone **ID** (not a per-repo number).
- **Pagination**: `page`/`perPage` (Forgejo clamps `limit` to the server's
  `MAX_RESPONSE_ITEMS`, default 50) plus cursor-style `after` = next page number.
  `pageInfo` includes `hasNextPage`, `endCursor`, `totalCount` (from
  `X-Total-Count`).
- **`push_files`**: the Forgejo contents API has no multi-file commit endpoint, so
  each file is committed in sequence with the same message (noted in the result).
- **`draft` PRs / `maintainer_can_modify` / `state_reason` / issue `type` /
  `issue_fields` / parent-issue params**: accepted for call compatibility, reported
  as ignored in a `warnings` field.
- **Search semantics**: Forgejo does keyword search (GitHub search syntax is
  approximated: `state:` is extracted as a filter, remaining terms are keywords).
  The GitHub connector's semantic issue search has no Forgejo equivalent.
- **`get_check_runs`** maps to Forgejo commit statuses (the closest equivalent).

## Development

```sh
cargo test          # unit + wiremock API tests + end-to-end stdio MCP test
cargo clippy --all-targets
```

The end-to-end test (`tests/mcp_stdio.rs`) spawns the compiled binary, performs the
MCP `initialize` handshake, lists all 45 tools over stdio, and calls several of
them against a mock Forgejo server.

## License

MIT
