# me-mcp: stdio MCP server (lint_contract + ME testnet tools). Build from the harbor/ directory:
#   docker build -f me-mcp/Dockerfile -t me-mcp .
# Low-memory machines: add  --build-arg CARGO_BUILD_JOBS=2
FROM rust:1-slim-bookworm AS build
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY me-client ./me-client
COPY me-lint ./me-lint
COPY me-mcp ./me-mcp
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p me-mcp && cp target/release/me-mcp /me-mcp

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /me-mcp /usr/local/bin/me-mcp
# lint_contract may only read inside ME_LINT_ROOTS; mount contracts at /work (read-only is fine).
ENV ME_LINT_ROOTS=/work
WORKDIR /work
ENTRYPOINT ["me-mcp"]
