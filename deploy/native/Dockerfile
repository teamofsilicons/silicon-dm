# syntax=docker/dockerfile:1.7
# Builds DM's production release: files for the host itself, never an image to run.
#   docker build --file deploy/native/Dockerfile --build-context site=web --build-context deploy=deploy \
#     --output type=tar,dest=release.tar .
ARG RUST_VERSION=1.98.0

FROM rust:${RUST_VERSION}-slim-bookworm AS rust

# The host's own system, so the programs need no newer C library than it has.
FROM public.ecr.aws/amazonlinux/amazonlinux:2023 AS service
RUN dnf install --assumeyes --quiet gcc gcc-c++ cmake make
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:/usr/bin:/bin
WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml build.rs openapi.yaml ./
COPY migrations ./migrations
COPY src ./src
COPY crates ./crates
COPY docs ./docs
RUN cargo build --locked --release --bins

FROM node:24-bookworm-slim AS website
WORKDIR /app
RUN corepack enable && corepack prepare pnpm@10.33.0 --activate
COPY --from=site package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY --from=site . .
RUN pnpm typecheck && pnpm lint && pnpm test && NEXT_OUTPUT=standalone pnpm build

FROM scratch
COPY --from=service /build/target/release/dm-api /build/target/release/dm-worker /build/target/release/dm-migrate /bin/
COPY --from=website /usr/local/bin/node /bin/node
COPY --from=website /app/.next/standalone /web
COPY --from=website /app/.next/static /web/.next/static
COPY --from=website /app/public /web/public
COPY --from=deploy --chmod=755 native/dm-web /bin/dm-web
COPY --from=deploy native/dm@.service native/web.conf runtime-grants.sql /
