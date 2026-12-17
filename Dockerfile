# syntax=docker/dockerfile:1
#
# Builds any single binary crate in the shacore workspace into a minimal,
# distroless runtime image. Which crate/binary gets built is a build arg,
# so this one Dockerfile serves shacore-cli, mvp-api-service, and
# quantum-portfolio-api without duplication:
#
#   docker build --build-arg PACKAGE=mvp-api-service --build-arg BIN=mvp-api-service \
#     -t shacore/mvp-api-service .
#
#   docker build --build-arg PACKAGE=shacore-cli --build-arg BIN=shacore \
#     -t shacore/cli .
#
# Uses cargo-chef so `cargo build`'s dependency graph is cached in its own
# Docker layer: editing application code does NOT re-download/re-compile
# every third-party crate (tokio, axum, wgpu, ...) on every build.

ARG RUST_VERSION=1.97

# ---------------------------------------------------------------------------
# Stage 1: chef base
# ---------------------------------------------------------------------------
FROM lukemathwalker/cargo-chef:latest-rust-${RUST_VERSION} AS chef
WORKDIR /app

# ---------------------------------------------------------------------------
# Stage 2: compute the dependency "recipe" from Cargo manifests only
# ---------------------------------------------------------------------------
FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# ---------------------------------------------------------------------------
# Stage 3: build dependencies (cached layer), then the actual binary
# ---------------------------------------------------------------------------
FROM chef AS builder
ARG PACKAGE=shacore-cli

COPY --from=planner /app/recipe.json recipe.json
# This layer only invalidates when Cargo.toml/Cargo.lock change anywhere
# in the workspace — not when application source changes.
RUN cargo chef cook --release --recipe-path recipe.json -p ${PACKAGE}

COPY . .
RUN cargo build --release -p ${PACKAGE}
# distroless has no shell, so create the writable data dir here and copy it
# across with the right owner (65532 = distroless "nonroot").
RUN mkdir /data

# ---------------------------------------------------------------------------
# Stage 4: minimal runtime image
# ---------------------------------------------------------------------------
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
ARG BIN=shacore

WORKDIR /app
COPY --from=builder /app/target/release/${BIN} /app/service
# Writable scratch/data location for a read-only root filesystem (the k8s
# manifest sets readOnlyRootFilesystem). The example stores uploads here.
COPY --from=builder --chown=65532:65532 /data /data
ENV APP_UPLOADS_DIR=/data/uploads
# distroless has no shell, so ENTRYPOINT can't reference $BIN at runtime —
# bake it into a fixed path instead.

EXPOSE 8080
USER nonroot:nonroot
ENTRYPOINT ["/app/service"]
