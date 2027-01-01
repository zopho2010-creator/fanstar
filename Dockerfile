# syntax=docker/dockerfile:1

# ---- Stage 1: build static frontend (web/dist) ----
FROM node:22-alpine AS web-builder
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
# The pages show the same icons as the components.
COPY gateway/components/icons.json /src/gateway/components/
RUN npm run build

# ---- Stage 2: the gateway, and the programs for Linux computers (static, so any distribution runs them) ----
# Workspace uses Rust edition 2024 (requires Rust >= 1.85).
FROM rust:1-alpine AS rust-builder
RUN apk add --no-cache musl-dev pkgconf openssl-dev openssl-libs-static
ENV OPENSSL_STATIC=1
WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY protocol/ ./protocol/
COPY gateway/ ./gateway/
COPY host/ ./host/
# Members that are not needed here: stubs keep Cargo.lock as it is.
COPY desktop/Cargo.toml ./desktop/Cargo.toml
COPY server/Cargo.toml ./server/Cargo.toml
COPY mock/Cargo.toml ./mock/Cargo.toml
COPY tests/Cargo.toml ./tests/Cargo.toml
# gateway/src/api/side.rs embeds these two stylesheets via include_str!
COPY web/src/styles/colors.css web/src/styles/kit.css ./web/src/styles/

RUN mkdir -p desktop/src server/src mock/src tests/src \
    && printf 'fn main() {}\n' | tee desktop/src/main.rs > server/src/main.rs \
    && touch mock/src/lib.rs tests/src/lib.rs \
    && cargo build --release --locked -p fan-gateway -p fan-host \
    && mkdir /out /out/linux \
    && cp target/release/fan-gateway /out/ \
    && cp target/release/fan-host target/release/fan-watch host/adapters/package.json host/adapters/package-lock.json /out/linux/

# ---- Stage 3: minimal runtime image ----
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system fan \
    && useradd --system --gid fan --home-dir /app --shell /usr/sbin/nologin fan

WORKDIR /app
COPY --from=rust-builder /out/fan-gateway /usr/local/bin/fan-gateway
COPY --from=rust-builder /out/linux /app/linux
COPY --from=web-builder /src/web/dist /app/web/dist

RUN mkdir -p /app/data /app/clients \
    && chown fan:fan /app/data

ENV FAN_DATA_DIR=/app/data \
    FAN_WEB_DIST=/app/web/dist \
    FAN_HOST_DIST=/app/linux,/app/clients

VOLUME ["/app/data"]
EXPOSE 8800

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8800/api/health || exit 1

USER fan
# It ends its connections in good order on this signal; docker would wait ten seconds and kill it.
STOPSIGNAL SIGINT
ENTRYPOINT ["/usr/local/bin/fan-gateway"]
CMD ["--host", "0.0.0.0", "--port", "8800"]
