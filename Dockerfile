# syntax=docker/dockerfile:1.7
#
# docker build .                    the pod: one small program and nothing else (deploy/pods/README.md)
# docker build --target runtime .   the image of the AWS container stack (.github/workflows/deployment-images.yml)

ARG RUST_VERSION=1.101.0

FROM rust:1-trixie AS source

# The image of a new Rust version comes days after the version. rust-toolchain.toml names the older one that
# deploy/native/Dockerfile builds today's release with.
ARG RUST_VERSION
RUN rustup toolchain install "$RUST_VERSION" --profile minimal
ENV RUSTUP_TOOLCHAIN=$RUST_VERSION

WORKDIR /build

# libopus, which compresses speech, is built with CMake.
RUN apt-get update && apt-get install --yes --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock rust-toolchain.toml build.rs openapi.yaml ./
COPY migrations ./migrations
COPY src ./src
COPY crates ./crates
COPY docs ./docs
COPY deploy/runtime-grants.sql ./deploy/

FROM source AS builder

RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --locked --release --bins \
    && install -D -m 0755 target/release/dm-api /out/dm-api \
    && install -D -m 0755 target/release/dm-worker /out/dm-worker \
    && install -D -m 0755 target/release/dm-migrate /out/dm-migrate

FROM debian:trixie-slim AS runtime

RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 silicon \
    && useradd --uid 10001 --gid silicon --no-create-home \
        --home-dir /nonexistent --shell /usr/sbin/nologin silicon

COPY --from=builder --chown=10001:10001 /out/ /usr/local/bin/

WORKDIR /app
USER 10001:10001

ENV DM_BIND_ADDR=0.0.0.0:8080

EXPOSE 8080
STOPSIGNAL SIGTERM

CMD ["dm-api"]

# dm-api is every DM program by its first argument, so the pod holds only this one.
FROM source AS server

RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --locked --release --package silicon-dm --bin dm-api \
    && install -D -m 0755 target/release/dm-api /out/server

FROM gcr.io/distroless/cc-debian13:nonroot AS pod

# Amazon signs its databases' certificates itself; production connects with sslmode=verify-full.
ADD --chmod=0444 https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /certificates/rds.pem
COPY --from=server /out/server /server

# What one copy may use (deploy/pods/README.md): at most five database connections, four for work and one that
# listens; two threads; 25 seconds to finish, the first five of them still taking requests. `migrate` sets the rights of the
# database user dm_accounts_runtime, which the server and the worker sign in as.
ENV DM_BIND_ADDR=0.0.0.0:8080 \
    DM_WORKER_HEALTH_ADDR=0.0.0.0:8080 \
    DM_DATABASE_MAX_CONNECTIONS=4 \
    DM_DATABASE_SHARED_LISTENER=true \
    DM_RUNTIME_DATABASE_ROLE=dm_accounts_runtime \
    DM_RUNTIME_THREADS=2 \
    DM_SHUTDOWN_TIMEOUT_SECONDS=25 \
    DM_SHUTDOWN_DRAIN_SECONDS=5 \
    PGSSLROOTCERT=/certificates/rds.pem

EXPOSE 8080
ENTRYPOINT ["/server"]
CMD ["serve"]
