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
| `--forgejo-token` | `FORGEJO_TOKEN` | Forgejo access token used for API calls (required). |

HTTP transport only:

| Flag | Env | Default | Description |
| --- | --- | --- | --- |
| `--bind` | `MCP_BIND` | `127.0.0.1:8080` | Listen address. |
| `--auth-token` | `MCP_AUTH_TOKEN` | | Bearer token clients must send (min. 32 chars). Required unless `--no-auth`. |
| `--no-auth` | `MCP_NO_AUTH` | `false` | Disable client authentication. Local development only. |
| `--allowed-host` | `MCP_ALLOWED_HOSTS` | `localhost,127.0.0.1,::1` | Accepted `Host` header values (comma-separated in the env var). Protects against DNS rebinding. |

Logging goes to stderr and is controlled by `RUST_LOG` (default `info`).

## Running

### stdio

```sh
FORGEJO_URL=https://forgejo.example.com FORGEJO_TOKEN=... forgejo-mcp stdio
```

### HTTP

```sh
export FORGEJO_URL=https://forgejo.example.com
export FORGEJO_TOKEN=...
export MCP_AUTH_TOKEN="$(openssl rand -hex 32)"
export MCP_ALLOWED_HOSTS=mcp.example.com
forgejo-mcp http --bind 127.0.0.1:8080
```

Endpoints:

- `/mcp`: MCP Streamable HTTP endpoint. Requires `Authorization: Bearer <MCP_AUTH_TOKEN>`.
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
