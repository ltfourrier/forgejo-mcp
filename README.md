# forgejo-mcp

A [Model Context Protocol](https://modelcontextprotocol.io) server for
[Forgejo](https://forgejo.org), written in Rust on top of the official
[`rmcp`](https://crates.io/crates/rmcp) SDK.

It speaks MCP over two transports:

- **stdio**, for clients that spawn the server as a subprocess;
- **Streamable HTTP**, for remote clients. The server only speaks plain HTTP:
  put it behind a reverse proxy that terminates TLS.

> Status: early scaffold. The only tool so far is `get_me`, which returns the
> Forgejo user the server is authenticated as.

## Build

```sh
cargo build --release
# binary: target/release/forgejo-mcp
```

## Configuration

Every flag can also be set through the environment variable shown.

| Flag | Env | Description |
| --- | --- | --- |
| `--forgejo-url` | `FORGEJO_URL` | Base URL of the Forgejo instance (required). Sub-path installs are supported. |
| `--forgejo-token` | `FORGEJO_TOKEN` | Server-wide Forgejo token. Required for stdio and for HTTP `static`/`none` modes; unused with `token-map`. |

HTTP transport only:

| Flag | Env | Default | Description |
| --- | --- | --- | --- |
| `--bind` | `MCP_BIND` | `127.0.0.1:8080` | Listen address. |
| `--auth` | `MCP_AUTH_MODE` | `static` | Client authentication mode, see below. |
| `--auth-token` | `MCP_AUTH_TOKEN` | | `static` mode: bearer token clients must send (min. 32 chars). |
| `--tokens-file` | `MCP_TOKENS_FILE` | | `token-map` mode: path to the tokens file. |
| `--allowed-host` | `MCP_ALLOWED_HOSTS` | `localhost,127.0.0.1,::1` | Accepted `Host` header values (comma-separated in the env var). Protects against DNS rebinding. |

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
The tokens file is TOML (see [`tokens.example.toml`](tokens.example.toml)):

```toml
[[agent]]
name = "agent-one"           # shown in logs
client_token = "..."         # sent by the agent; at least 32 characters
forgejo_token = "..."        # token of the agent's Forgejo account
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
- `/healthz`: liveness probe, no authentication.

The server shuts down gracefully on `SIGINT` / `SIGTERM`.

### Reverse proxy

The proxy must forward the original `Host` header (and it must be listed in
`MCP_ALLOWED_HOSTS`), and must not buffer responses, since MCP uses
Server-Sent Events. For example, with nginx:

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $host;
    proxy_http_version 1.1;
    proxy_buffering off;
    proxy_read_timeout 1h;
}
```

## Development

```sh
cargo fmt --all --check
cargo clippy --all-targets
cargo test
```

CI runs the same checks on every push and pull request.

## License

MIT
