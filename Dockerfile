# syntax=docker/dockerfile:1

# Build stage: compile a release binary.
FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin forgejo-mcp \
    && cp target/release/forgejo-mcp /forgejo-mcp

# Runtime stage: glibc, CA certificates and a non-root user, nothing else
# (no shell, no package manager).
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /forgejo-mcp /usr/local/bin/forgejo-mcp

# Inside a container the server must listen on all interfaces; publish the
# port on the host's loopback (or a private network) and put the reverse
# proxy in front.
ENV MCP_BIND=0.0.0.0:8080
EXPOSE 8080

# uid/gid 65532 ("nonroot").
USER nonroot:nonroot

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD ["/usr/local/bin/forgejo-mcp", "healthcheck"]

ENTRYPOINT ["/usr/local/bin/forgejo-mcp"]
CMD ["http"]
