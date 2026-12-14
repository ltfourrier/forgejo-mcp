# forgejo-mcp

A [Model Context Protocol](https://modelcontextprotocol.io) server for
[Forgejo](https://forgejo.org), written in Rust on top of the official
[`rmcp`](https://crates.io/crates/rmcp) SDK.

Development happens at
[forge.ltfourrier.net/laurent/forgejo-mcp](https://forge.ltfourrier.net/laurent/forgejo-mcp).
The [GitHub repository](https://github.com/ltfourrier/forgejo-mcp) is a
read-only mirror: open issues and pull requests on Forgejo.

It speaks MCP over two transports:

- **stdio**, for clients that spawn the server as a subprocess;
- **Streamable HTTP**, for remote clients. The server only speaks plain HTTP:
  put it behind a reverse proxy that terminates TLS.

> Status: early. The tools cover the pull request workflow (open a pull
> request, follow its CI, read review feedback, answer it, and merge) and
> issues (find, read, open, update and comment on them).

## Tools

Repositories are named by `owner` and `repo`, pull requests and issues by
`number`.
Results are trimmed-down JSON, not Forgejo's raw responses.

| Tool | What it does |
| --- | --- |
| `get_me` | The Forgejo user the server acts as. |
| `get_repo` | Default branch, clone URLs, allowed merge styles, permissions. |
| `create_pull_request` | Open a pull request (`base` defaults to the default branch; `draft` adds the `WIP:` prefix Forgejo uses for drafts). |
| `get_pull_request` | Title, description, state, draft, mergeability, head and base SHAs. |
| `list_pull_requests` | Pull requests by state, filterable by `head`, `base` and `author`. |
| `update_pull_request` | Change title, description or base; mark ready for review (`draft: false`); close or reopen. |
| `merge_pull_request` | Merge with a given or the repository's default style. Branch protection still applies (it is never forced); `head_sha` makes the merge fail if the branch moved. |
| `list_pull_request_comments` | Conversation comments, and reviews with their inline comments (file, line, diff hunk, resolved). |
| `create_pull_request_comment` | Comment on the conversation, or answer an inline review comment in its thread (`reply_to`). |
| `get_commit_status` | Combined CI status of a commit, branch or tag, with each check. |
| `list_action_runs` | Forgejo Actions runs, e.g. for a commit SHA; gives the run `id`. |
| `get_action_run_logs` | Jobs of a run and the end of the logs of the failed ones. Needs Forgejo 16 or newer. |
| `list_issues` | Issues (never pull requests) by state, filterable by `labels` (any of), `assignee`, `author` and words in the text. |
| `get_issue` | Title, description, state, labels, assignees, milestone, number of comments. |
| `create_issue` | Open an issue, with labels (by name) and assignees. |
| `update_issue` | Change title or description; close or reopen; replace labels or assignees. |
| `list_issue_comments` | Comments on an issue. |
| `create_issue_comment` | Comment on an issue. |

Forgejo serves pull requests through its issue API too, but the issue tools
refuse pull request numbers and `create_pull_request_comment` refuses issue
numbers. Disabling the tools of one kind therefore leaves no way to act on
it through the other.

Labels are given by name. Names are looked up in the repository's labels,
then in its organization's; an unknown name is an error, and the issue is
left unchanged.

### Disabling tools

Every tool is enabled by default. To turn tools off, list them in
`MCP_DISABLED_TOOLS` (or `--disable-tool`), comma-separated:

```sh
MCP_DISABLED_TOOLS=merge_pull_request,update_pull_request forgejo-mcp http ...
```

In `token-map` mode, an `[[agent]]` entry can also have its own
`disabled_tools = ["..."]`, which adds to the server-wide list for that
agent only.

A disabled tool is fully off, not just hidden: it is not listed, and a call
to it by name is rejected before any request reaches Forgejo, with the same
error as a tool that does not exist. Unknown tool names are a startup error,
so a typo cannot leave a tool enabled.

This controls what the MCP server does on an agent's behalf. The actual
security boundary is the Forgejo account behind each agent: give it only
the repositories and permissions it needs, and use branch protection to
control who can merge.

## Build

```sh
cargo build --release
# binary: target/release/forgejo-mcp
```

## Git access

With the HTTP transport, the server is also a git proxy, so that clients can
clone and push without holding a Forgejo token. Clients use the same client
token as for MCP; the server forwards the git traffic to Forgejo with the
Forgejo token of the client's account.

```
https://mcp.example.com/git/<owner>/<repo>.git
```

Only git's smart HTTP protocol is proxied (clone, fetch, pull, push), and
nothing else of Forgejo is reachable this way. Git LFS is not supported.
Pushes are subject to the Forgejo account's permissions and to branch
protection, as usual.

Git can send the client token in either of two ways:

```sh
# As a bearer token, for this host only (nothing is stored in .git/config):
git config --global http.https://mcp.example.com/.extraHeader "Authorization: Bearer $MCP_TOKEN"

# Or as the password of HTTP basic auth (any user name), e.g. via a
# credential helper or, less safely, in the URL:
git clone https://agent:$MCP_TOKEN@mcp.example.com/git/acme/app.git
```

In environments that only allow configuration through environment variables:

```sh
export GIT_CONFIG_COUNT=1
export GIT_CONFIG_KEY_0=http.https://mcp.example.com/.extraHeader
export GIT_CONFIG_VALUE_0="Authorization: Bearer $MCP_TOKEN"
```

Set `MCP_PUBLIC_URL` and `get_repo` also returns `proxy_clone_url`, so that
agents know which URL to clone.

## Configuration

Every flag can also be set through the environment variable shown.

| Flag | Env | Description |
| --- | --- | --- |
| `--forgejo-url` | `FORGEJO_URL` | Base URL of the Forgejo instance (required). Sub-path installs are supported. |
| `--forgejo-token` | `FORGEJO_TOKEN` | Server-wide Forgejo token. Required for stdio and for HTTP `static`/`none` modes; unused with `token-map`. |
| `--disable-tool` | `MCP_DISABLED_TOOLS` | Tools to disable for every client, comma-separated. See [Disabling tools](#disabling-tools). |

HTTP transport only:

| Flag | Env | Default | Description |
| --- | --- | --- | --- |
| `--bind` | `MCP_BIND` | `127.0.0.1:8080` | Listen address. |
| `--auth` | `MCP_AUTH_MODE` | `static` | Client authentication mode, see below. |
| `--auth-token` | `MCP_AUTH_TOKEN` | | `static` mode: bearer token clients must send (min. 32 chars). |
| `--tokens-file` | `MCP_TOKENS_FILE` | | `token-map` mode: path to the tokens file. |
| `--allowed-host` | `MCP_ALLOWED_HOSTS` | `localhost,127.0.0.1,::1` | Accepted `Host` header values (comma-separated in the env var). Protects against DNS rebinding. |
| `--public-url` | `MCP_PUBLIC_URL` | | Public base URL of the server, e.g. `https://mcp.example.com`. Used for `proxy_clone_url` in `get_repo`. |

### Accounts and client authentication

With **stdio**, every call acts as the `FORGEJO_TOKEN` account.

With **HTTP**, clients authenticate with `Authorization: Bearer <client token>`.
Client tokens are issued by the operator and are distinct from Forgejo
tokens, which never leave the server: a client can only do what this
server's tools allow, and never holds a Forgejo token it could use directly.

| Mode | Client tokens | Forgejo account |
| --- | --- | --- |
| `static` | one, `MCP_AUTH_TOKEN` | `FORGEJO_TOKEN` |
| `token-map` | one per agent, from `MCP_TOKENS_FILE` | one per agent, from the same file |
| `none` | none (local development only) | `FORGEJO_TOKEN` |

In `token-map` mode, give each agent its own Forgejo account so that its
actions are attributed to it and its permissions can be scoped in Forgejo.
The account's token needs `write:repository` and `write:issue` (issues, and
pull request comments, which go through Forgejo's issue API), plus
`read:user` for `get_me`. To use organization-wide labels in `create_issue`
and `update_issue`, it also needs `read:organization`; without it, only the
repository's own labels are found.
The tokens file is TOML (see [`tokens.example.toml`](tokens.example.toml)):

```toml
[[agent]]
name = "agent-one"           # shown in logs
client_token = "..."         # sent by the agent; at least 32 characters
forgejo_token = "..."        # token of the agent's Forgejo account
disabled_tools = []          # optional, see "Disabling tools"
```

Keep it readable by the server user only (`chmod 600`); the server warns
otherwise. Changes take effect on restart.

The account is resolved on every HTTP request, not once per MCP session.

Logging goes to stderr and is controlled by `RUST_LOG` (default `info`).

## Running

### stdio

```sh
FORGEJO_URL=https://forgejo.example.com FORGEJO_TOKEN=... forgejo-mcp stdio
```

### HTTP

```sh
export FORGEJO_URL=https://forgejo.example.com
export MCP_ALLOWED_HOSTS=mcp.example.com
export MCP_TOKENS_FILE=/etc/forgejo-mcp/tokens.toml
forgejo-mcp http --auth token-map --bind 127.0.0.1:8080
```

Endpoints:

- `/mcp`: MCP Streamable HTTP endpoint. Requires `Authorization: Bearer <client token>`.
- `/git/<owner>/<repo>.git`: git proxy, see [Git access](#git-access). Requires the client token (bearer or basic-auth password).
- `/healthz`: liveness probe, no authentication.

The server shuts down gracefully on `SIGINT` / `SIGTERM`.

### Docker

The image runs `forgejo-mcp http` as a non-root user (uid/gid `65532`) on a
distroless base, listens on `0.0.0.0:8080` inside the container, and has a
health check built in (`forgejo-mcp healthcheck`, which probes `/healthz`).

```sh
docker build -t forgejo-mcp .
```

Pushes to `main` publish `latest` (plus `sha-<commit>`); tags `vX.Y.Z`
publish `X.Y.Z` and `X.Y`. The image is published to both
`ghcr.io/ltfourrier/forgejo-mcp` and
`forge.ltfourrier.net/laurent/forgejo-mcp`, by Forgejo Actions with the
`GHCR_TOKEN` (GitHub token with `write:packages`) and
`REGISTRY_TOKEN` (Forgejo token with `write:package`) repository
secrets. While the ghcr.io package is
private, log in first: `docker login ghcr.io` with a personal access token
that has the `read:packages` scope.

[`deploy/compose.yaml`](deploy/compose.yaml) is a ready-to-edit example for
`token-map` mode. The tokens file is bind-mounted read-only; since the server
runs as uid `65532`, give that uid the file and keep it private:

```sh
sudo chown 65532:65532 tokens.toml && sudo chmod 600 tokens.toml
```

(Alternatively, set `user:` in the compose file to the uid owning the file.)
Publish the port on loopback only (`127.0.0.1:8080:8080`) and point the
reverse proxy at it, or put both containers on a shared Docker network.

### Reverse proxy

The proxy must forward the original `Host` header (and it must be listed in
`MCP_ALLOWED_HOSTS`), and must not buffer responses, since MCP uses
Server-Sent Events. For the git proxy, it must also allow large request
bodies. For example, with nginx:

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $host;
    proxy_http_version 1.1;
    proxy_buffering off;
    # Git pushes can be large: stream them instead of buffering or capping.
    proxy_request_buffering off;
    client_max_body_size 0;
    proxy_read_timeout 1h;
}
```

## Development

```sh
cargo fmt --all --check
cargo clippy --all-targets
cargo test
```

CI runs on Forgejo Actions (`.forgejo/workflows`): the same checks, plus a
Docker build and smoke test, on every pull request and every push to `main`.
The `CI passed` job succeeds only when all of them do: it is the one status
check to require for merging. The jobs run on runners labelled `docker`, and
the Docker jobs need a Docker daemon reachable from the job container (for
example a docker-in-docker service, passed to jobs through `DOCKER_HOST`).

## License

MIT
