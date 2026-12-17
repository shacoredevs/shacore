# shacore

![CI](https://github.com/shacoredevs/shacore/actions/workflows/ci.yml/badge.svg)

**The Rust-native engine for the agentic and cloud era.** Describe your system once, in
Rust, and let the compiler derive the APIs, the infrastructure, the clients and the guard
rails — for the services, agents, devices and simulations you build.

shacore starts as a **secure backend framework** (that is the working MVP today) and is
designed to grow into a foundation for **AI & agents, cloud engineering & operations,
embedded systems, robotics & IoT, game engines, and quantum-classical computing** — all
unified under one Cargo workspace and one shared kernel, with Screaming Architecture &
Domain Inversion.

Inspired by the "Infrastructure-from-Code" model (à la encore.dev), reimplemented with
Rust's compile-time guarantees: procedural macros extract API/infra metadata at compile
time instead of relying on external static analysis of a dynamic language.

> **Who, why, and where this is going:** [`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md)
> (mission, values, roadmap, community, contacts) ·
> [`SHACORE_BUSINESS_PLAN.md`](./SHACORE_BUSINESS_PLAN.md) ·
> [`SHACORE_ORGANIZATION_PLAN.md`](./SHACORE_ORGANIZATION_PLAN.md) *(both are sample plans)*

## Why shacore

* **Built for people *and* agents.** Typed routes, generated OpenAPI and SDKs, and explicit
  permissions make a service legible to machines as well as humans.
* **Secure by default.** Routes are private unless marked `public`; misconfiguration stops
  start-up; every security claim points at a test.
* **One kernel, many domains.** Each domain crate depends inward on `shacore-core`, never
  on a sibling, so enabling one never pulls in the others.
* **Honest about maturity.** What is verified and what is not is documented in
  [`PRODUCTION.md`](./PRODUCTION.md) and [`SECURITY.md`](./SECURITY.md).

## Workspace layout

| Path | Purpose |
| --- | --- |
| `shacore-cli/` | Developer CLI (`shacore app create`, `shacore dev`, `shacore run`, `shacore build`, ...) |
| `crates/shacore` | Public facade crate — re-exports domains behind feature flags |
| `crates/shacore-core` | Shared kernel: context, telemetry, error handling, async primitives |
| `crates/shacore-macro` | Proc-macro engine (`#[shacore::api]`, `#[shacore::service]`) |
| `crates/shacore-api` | Web services / HTTP engine (Axum + Hyper) |
| `crates/shacore-storage` | Object storage primitive (`Bucket`) — provider-agnostic via `object_store` |
| `crates/shacore-sqldb` | Postgres primitive (`Database`) — deliberately Postgres-specific, via `sqlx` |
| `crates/shacore-cache` | Cache primitive (`Cache`) — Redis or in-memory, via the `redis` crate |
| `crates/shacore-cron` | Scheduled jobs (`Scheduler`) — interval + cron expressions, overlap protection, optional once-per-tick across replicas |
| `crates/shacore-pubsub` | Typed pub/sub (`PubSub`/`Topic`) — at-least-once, retries, dead letters; Redis Streams or in-memory |
| `crates/shacore-corexx` | Quantum-classical hybrid engine *(scaffold)* |
| `crates/shacore-ai` | AI & agents: LLM orchestration, vector store, agent tool runtime *(scaffold)* |
| `crates/shacore-net` | gRPC / QUIC / low-latency binary messaging *(scaffold)* |
| `crates/shacore-game` | Game servers, simulation & state replication *(scaffold)* |
| `crates/shacore-iot` | Edge, embedded, IoT & robotics (`no_std`-friendly) primitives *(scaffold)* |
| `crates/shacore-cloud` | Cloud & cloud operations: Infrastructure-from-Code / Kubernetes provisioner *(scaffold)* |
| `examples/` | Reference implementations |

## Status

MVP focus: `shacore-api` + `shacore-cli`, plus three infrastructure primitives
(`shacore-storage`, `shacore-sqldb`, `shacore-cache`), plus background-work primitives (`shacore-cron`, `shacore-pubsub`). Everything else is scaffolded
but intentionally inert until the later phases of the roadmap — the phased plan for
agents, cloud automation, edge/IoT, game, networking and quantum is in
[`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md#8-roadmap). A scaffold is only exposed through
the `shacore` facade once it is documented, tested and independently publishable.

## Community, support and contact

Shacore is open source under **MIT OR Apache-2.0**. Contributing guidelines, sponsors, social
links and support/security contacts are collected in
[`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md#10-contributing). Report vulnerabilities
privately, as described in [`SECURITY.md`](./SECURITY.md).

## New here? Start with the step-by-step guide

**[`GETTING_STARTED.md`](./GETTING_STARTED.md)** builds a real service from
`cargo install shacore-cli` up through authentication, validation, a Postgres-backed
resource, a read-through cache, and file uploads — one runnable step at a time, each one
confirmed with a real `curl` command and its actual output. If you haven't used shacore
before, start there, not here.

`examples/mvp-api-service` is the finished version of that same walkthrough — every
feature wired up together in one real, running service — and `examples/quantum-portfolio-api`
shows the multi-service-workspace shape. Both are described in more depth in each
example's own `README.md`.

Three more examples follow the three layouts in `SHACORE_APP_STRUCTURE.md` and are written
for beginners (heavily commented, each with a `scripts/smoke.sh`): a single-service
**todo app** (`examples/tier1-todo-app`), a **hotel booking** app with one directory per
service (`examples/tier2-hotel-booking`), and an **e-commerce platform** of grouped
services behind a gateway — cookie and bearer auth, CSRF, CORS, rate limits, Redis,
object storage and scheduled jobs (`examples/tier3-ecommerce-platform`).

## Production readiness

Services get secure defaults with no code — body/time limits, security headers, panic
containment, redacted server errors, request IDs — plus opt-in CORS, per-IP rate limiting
and Prometheus `/metrics`, JWT + Argon2id auth helpers, and versioned Postgres migrations.
Read **[`SECURITY.md`](./SECURITY.md)** (threat model, what's verified, known limits) and
**[`PRODUCTION.md`](./PRODUCTION.md)** (pre-launch checklist, every `SHACORE_*` variable,
and an honest list of what has *not* been verified yet — CI on GitHub, Docker/Kubernetes
builds, cloud storage).

## Building

```bash
cargo build --workspace
```

Individual domains are opt-in via features on the `shacore` facade crate, e.g.:

```toml
shacore = { version = "0.1", features = ["api", "ai"] }
```

## CI/CD

Every push and PR to `main` runs the full gate in `.github/workflows/ci.yml`:

| Job | What it catches |
| --- | --- |
| `fmt` | Formatting drift (`cargo fmt --check`) |
| `check` | Compile errors with all features on |
| `feature-matrix` | Compile errors that only show up with **one specific feature** on, or with defaults off — the class of bug where a crate only breaks for consumers using a feature subset (uses `cargo-hack`) |
| `clippy` | Lints, denied as errors |
| `test` | `cargo test --workspace --all-features` |
| `doc` | Broken doc comments / intra-doc links, denied as errors |
| `audit` | Known security advisories (RUSTSEC) in the resolved dependency tree |
| `deny` | License compliance + duplicate/banned dependency policy (`deny.toml`) |

`ci-success` aggregates all of the above into one required status check —
point branch protection at that single job rather than listing all eight.

Pushing a tag like `v0.1.0` triggers `.github/workflows/release.yml`, which
re-runs `check`+`test` as a gate, then builds and publishes `shacore-cli`
binaries for Linux and macOS (x86_64 + arm64) to a GitHub Release.

**One-time repo setup** (can't be done from files in this zip — needs repo
admin access):
1. Settings → Branches → add a protection rule on `main` requiring the
   `CI success` status check before merge.
2. Settings → Secrets: none required for CI/`audit`/`deny`; `release.yml`
   only needs the default `GITHUB_TOKEN` (already provided by Actions).

### Running the same checks locally before pushing

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-features
cargo install cargo-hack --locked   # one-time
cargo hack check --workspace --each-feature --no-dev-deps
cargo test --workspace --all-features
```

## Containers, Kubernetes, and the cloud

```bash
# Local dev stack (service + Postgres + Redis)
docker compose up --build
curl http://localhost:8080/healthz

# Build any single binary crate into a minimal distroless image
docker build --build-arg PACKAGE=mvp-api-service --build-arg BIN=mvp-api-service \
  -t shacore/mvp-api-service .

# Preview what would be applied to a cluster, without a cluster
kustomize build k8s/overlays/dev
```

- **`Dockerfile`** — parameterized multi-stage build (`cargo-chef` for
  dependency-layer caching, `distroless` runtime) reused across every
  binary crate in the workspace.
- **`docker-compose.yml`** — the local infra stack (Postgres, Redis) a
  service expects; the manual stand-in for `shacore dev` until
  `shacore-cli/src/dev_server` is implemented.
- **`k8s/`** — Kustomize base + `dev`/`production` overlays (Deployment,
  Service, HPA, PodDisruptionBudget, Ingress+TLS for prod).
- **`.github/workflows/docker.yml`** — builds & pushes multi-arch images to
  GHCR on push to `main` and on version tags.
- **`.github/workflows/deploy.yml`** — manually-triggered, environment-gated
  deploy to a cluster via `kustomize`/`kubectl`.

Full writeup — including why CD is manual for now and how this maps onto
`shacore-cloud`'s eventual automated provisioning — is in **[`CLOUD.md`](./CLOUD.md)**.

## The `shacore` CLI

```bash
shacore app create my-platform   # new app (workspace) or new service, context-sensitive
shacore dev                      # bring up local infra (Postgres, Redis)
shacore run                      # build + run every service, logs prefixed per-service
shacore build                    # generate this service's OpenAPI spec
shacore check                    # verify the app layout rules
```

Design rationale — including which Encore-CLI-inspired commands are
deliberately *not* implemented yet, and why — is in
**[`CLI_DESIGN.md`](./CLI_DESIGN.md)**.

## Using `shacore-api` in your own project

Whether you're building one service or a Cargo workspace of several
(microservices), depend on the `shacore` facade crate — never on
`shacore-api`/`shacore-macro` directly, since macro-generated code relies
on paths that only resolve through the facade. Worked examples of both
project shapes, including the microservices/workspace case, are in
**[`PROJECT_STRUCTURES.md`](./PROJECT_STRUCTURES.md)**. The full guide to organising an
application — a single service, one directory per service, and larger grouped applications — is
**[`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md)**; `shacore check` verifies it.

### Less boilerplate, safer defaults

* `shacore` is the only dependency a service needs: `#[shacore::main]` (instead of
  `#[tokio::main]`), `#[shacore::test]`, `#[shacore::model]` (serde + schema derives) and
  `shacore::{Result, tokio, serde, serde_json, anyhow}`.
* **Routes are private by default.** Write `public` to open one
  (`#[shacore::api(method = GET, path = "/about", public)]`) and `roles = ["admin"]` to
  restrict one. Details in `GETTING_STARTED.md`.

### One exception: `garde`'s `#[derive(Validate)]`

Everything re-exported from `shacore::api` (`axum`, `axum_extra`,
`inventory`, `tower_http`, `futures_util`, `garde`) can be *used* purely
through that path — `shacore::api::axum::Json`,
`shacore::api::garde::Validate`, and so on — with no extra line in your
`Cargo.toml`. `garde`'s validation **derive macro** is the one exception:
its generated code references `::garde::...` directly, and Rust's extern
prelude only resolves that crate name at your derive's call site if
`garde` is a *direct* dependency of your own crate, not merely re-exported
through `shacore::api::garde`. So if you write
`#[derive(shacore::api::garde::Validate)]` anywhere, add one line:

```toml
[dependencies]
shacore = { version = "0.1", features = ["api"] }
garde   = "0.22"
```

`#[shacore::model]` does not take over `garde`'s derive for the same reason. You still never write code *against* `garde` directly — only this one
manifest line — so the "depend on one crate" promise holds in substance,
even though Rust's macro-hygiene rules require `garde`'s name in your
`Cargo.toml` too.

## Storage, a database, and a cache

`shacore-storage`, `shacore-sqldb`, and `shacore-cache` are separate crates — not
(yet) re-exported through the `shacore` facade, since they're still `publish = false`
pre-crates.io (see each crate's own `Cargo.toml` for why; the plan is for `shacore` to
re-export them the same way it does `shacore-api` once they're published). Depend on
whichever ones you need directly, by path if you're working inside this workspace:

```toml
[dependencies]
shacore         = { path = "crates/shacore", features = ["api"] }
shacore-storage = { path = "crates/shacore-storage" }
shacore-sqldb   = { path = "crates/shacore-sqldb" }
shacore-cache   = { path = "crates/shacore-cache" }
shacore-cron    = { path = "crates/shacore-cron" }      # scheduled jobs
shacore-pubsub  = { path = "crates/shacore-pubsub" }    # events
```

Each has its own `README.md` with a quick example, and `GETTING_STARTED.md` walks
through wiring all three into a real service (including the pattern this workspace
uses for making a database optional at startup — degrade gracefully when it's not
configured, but fail loudly if it's configured and broken).
