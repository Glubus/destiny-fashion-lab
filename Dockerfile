# syntax=docker/dockerfile:1.7
#
# Destiny Fashion Lab, production image: Loco server + Leptos wasm bundle.
#
#   docker build -t d2fl:latest .
#   docker build --build-arg BUILD_JOBS=2 -t d2fl:latest .   # fewer build jobs

ARG RUST_VERSION=1.100.1
ARG CARGO_LEPTOS_VERSION=0.3.13

# Files extracted from the game (the iridescence lookup, the animated dyes'
# programs, the cross-item rules) are not in the repository: put them in
# `game-assets/` to serve them from /pkg; without them, the viewer draws dyes
# frozen and plain, and every part whatever else is equipped.

# --- builder -----------------------------------------------------------------
FROM rust:${RUST_VERSION}-bookworm AS builder
ARG CARGO_LEPTOS_VERSION
# Compile jobs at once; every core when not given.
ARG BUILD_JOBS

RUN rustup target add wasm32-unknown-unknown
# Pinned like the version the project is developed with.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=d2fl-registry \
    --mount=type=cache,target=/usr/local/cargo/git,id=d2fl-git \
    CARGO_BUILD_JOBS="${BUILD_JOBS:-$(nproc)}" \
    cargo install --locked cargo-leptos --version ${CARGO_LEPTOS_VERSION}

WORKDIR /src
COPY . .

# cargo-leptos fetches wasm-bindgen-cli (version of Cargo.lock) and wasm-opt
# on first use; its download cache is kept too. Everything the runtime stage
# needs is copied to /out inside this same RUN, the cache mounts are not part
# of the layer.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=d2fl-registry \
    --mount=type=cache,target=/usr/local/cargo/git,id=d2fl-git \
    --mount=type=cache,target=/src/target,id=d2fl-target \
    --mount=type=cache,target=/root/.cache/cargo-leptos,id=d2fl-leptos-tools \
    CARGO_BUILD_JOBS="${BUILD_JOBS:-$(nproc)}" \
    cargo leptos build --release --precompress \
    && mkdir -p /out \
    && cp target/release/server-cli /out/server-cli \
    && cp -r target/site /out/site \
    && cp -r crates/server/config /out/config \
    && if [ -d game-assets ]; then \
         for f in game-assets/*; do \
           cp "$f" /out/site/pkg/ && gzip -9kf "/out/site/pkg/$(basename "$f")"; \
         done; \
       fi

# --- runtime -----------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

# ca-certificates: TLS to bungie.net. curl: container healthcheck.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 d2fl \
    && useradd --uid 1000 --gid 1000 --no-create-home --shell /usr/sbin/nologin d2fl \
    && mkdir -p /app/data \
    && chown 1000:1000 /app/data

WORKDIR /app
COPY --from=builder /out/server-cli /app/server-cli
COPY --from=builder /out/config /app/config
COPY --from=builder /out/site /app/site

# Required at run time (see .env.example): HOST, PUBLIC_URL,
# DATABASE_URL, CDN_CACHE_DIR, BUNGIE_*, TOKEN_KEY; behind a reverse proxy,
# TRUSTED_PROXIES; optional CDN_CACHE_MAX_BYTES. The persistent data (SQLite
# database, `cdn/` cache with the outfit previews) goes in the /app/data volume.
ENV LOCO_ENV=production \
    SITE_ROOT=/app/site \
    PORT=5150 \
    BINDING=0.0.0.0

USER 1000:1000
EXPOSE 5150
VOLUME ["/app/data"]

HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/_ping" >/dev/null || exit 1

ENTRYPOINT ["/app/server-cli"]
CMD ["start"]
