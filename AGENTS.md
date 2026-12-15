# Notes for contributors and coding agents

The [README](README.md) describes what the server does, how to configure
and run it. This file is what you need to change the code.

## Commands

Run these before pushing; CI runs the same, and fails on any of them:

```sh
cargo fmt --all --check
RUSTFLAGS="-D warnings" cargo clippy --all-targets --locked
cargo test --locked
```

CI sets `RUSTFLAGS=-D warnings`, so a clippy or compiler warning fails the
build, and `--locked`, so commit `Cargo.lock` with any dependency change.
`tests/git.rs` needs `git` (with `git http-backend`) on the `PATH`. No real
Forgejo instance is needed: the tests use a mock.

## Code map

| Path | What it holds |
| --- | --- |
| `src/main.rs` | Entry point: parses the CLI, starts the stdio or HTTP transport. |
| `src/config.rs` | CLI flags and env vars (`config::Command`), tokens-file parsing (`TokenMap`). |
| `src/auth.rs` | Client authentication: bearer token to `Identity` (Forgejo client + disabled tools). |
| `src/http.rs` | axum router: `/mcp`, `/healthz`, git proxy routes, `Host` check. |
| `src/git.rs` | Git smart HTTP proxy (`/git/{owner}/{repo}.git`). |
| `src/forgejo.rs` | Forgejo API client, `ApiError`, and path helpers `repo_path` / `segment`. |
| `src/server.rs` | `ForgejoServer`: hand-written `ServerHandler` (tool listing and dispatch, disabling), `respond`, the server `INSTRUCTIONS`. |
| `src/tools/mod.rs` | `all_tools()`, shared argument types, `Kind` / `ensure_kind`, helpers (`pick`, `login`, paging limits). |
| `src/tools/{repos,pulls,issues,actions}.rs` | The tools, one `#[tool_router]` group per file. |
| `src/healthcheck.rs` | `forgejo-mcp healthcheck`, the Docker health probe (the image is distroless, no curl). |
| `tests/http.rs` | End-to-end tests over HTTP against a mock Forgejo (`mock_forgejo`). |
| `tests/git.rs` | Git proxy tests with real `git` against a `git http-backend` mock. |

## Invariants

Do not break these; they are the point of the design.

- **Clients never hold Forgejo tokens.** HTTP clients authenticate with a
  client token issued by the operator; the server maps it to a Forgejo token
  that never leaves the server. Never add a way to pass a Forgejo token
  through from the client, or to return one.
- **stdio is a single account** (`FORGEJO_TOKEN`). In HTTP `token-map` mode,
  the identity is resolved on every request, never cached per MCP session.
  Tools get their Forgejo client with `self.client(&ctx)`.
- **A disabled tool is fully off.** It is not listed *and* a call by name is
  rejected in `ServerHandler::call_tool`, with the same error as an unknown
  tool. This is why `server.rs` does not use `#[tool_handler]`. Unknown names
  in the disabled list are a startup error.
- **Disabling one kind cannot be bypassed through another.** Forgejo serves
  pull requests through its issue API; tools that take an issue or pull
  request number check it with `ensure_kind`.
- **No TLS in the server.** It speaks plain HTTP behind a reverse proxy.
- Build API paths only with `forgejo::repo_path` / `segment`, which
  percent-encode and reject `.` / `..`.

## Adding a tool

1. Add a method with `#[tool(description = ..., annotations(...))]` to the
   right group in `src/tools/` (or a new file with its own
   `#[tool_router(router = ..., vis = "pub(crate)")]`, added to
   `all_tools()`). Mark read-only tools with `read_only_hint = true`.
2. Return `Ok(respond(outcome))`: Forgejo errors become tool errors
   (`is_error`), not protocol errors.
3. Return trimmed JSON (`pick` the fields worth showing), not Forgejo's raw
   response.
4. If it takes an issue or pull request number, check it with `ensure_kind`.
5. Test it in `tests/http.rs`: extend `mock_forgejo` and assert on the
   recorded writes.
6. Document it in the README's tool table, and in `INSTRUCTIONS` in
   `src/server.rs` if it changes the typical workflow. If it needs a new
   token scope, say so in the README.

## Forgejo API notes

- There is no draft field: drafts are a `WIP:` title prefix.
- `head` / `base` filters on pull request lists and the Actions job and log
  endpoints need Forgejo 16 or newer.
- Pull request conversation comments go through the issue API (token scope
  `write:issue`).
- There is no endpoint to reply to or resolve an inline review thread;
  replies are posted as a `COMMENT` review on the same path and line.
- The `forgejo-api` crate on crates.io ships Forgejo's swagger file, a
  convenient offline reference for endpoints and fields.

## Workflow

- Never push to `main`. Work on a branch and open a pull request on the
  Forgejo repository (the GitHub repository is a read-only mirror).
- The `CI passed` job in `.forgejo/workflows/ci.yml` is the required check.
  If you add a CI job, add it to that job's `needs`.
- Keep the README in sync with any user-visible change (tools, flags, env
  vars, token scopes).
- Pull request descriptions explain what changes and why, and how it was
  tested.
