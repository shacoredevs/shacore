# Using `shacore-api` in your own projects

> The complete, rule-backed guide to app layout (including grouped services for large
> applications, service-to-service calls and data ownership) is
> [`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md). This page keeps the minimal code
> for the two basic shapes.

Two shapes cover almost everyone: a single service, and a Cargo workspace
of several services (the microservices case). Both are shown here as
actual directory trees plus the code that makes them work today, with
`shacore-api` as it exists right now — not the aspirational full runtime.

## Shape 1: a single service

```
my-service/
├── Cargo.toml
└── src/
    ├── main.rs
    └── routes/
        ├── mod.rs
        └── users.rs
```

```toml
# Cargo.toml
[package]
name = "my-service"
version = "0.1.0"
edition = "2021"

[dependencies]
shacore = { version = "0.1", features = ["api"] }
tokio   = { version = "1", features = ["full"] }
anyhow  = "1"
```

```rust
// src/main.rs
mod routes;

use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("my-service")?;
    let ctx = Context::from_env("my-service")?; // reads SHACORE_BIND_ADDR, SHACORE_ENV
    shacore::api::engine::serve(ctx.clone(), ctx.config().bind_addr).await?;
    Ok(())
}
```

```rust
// src/routes/users.rs
#[shacore::api(method = GET, path = "/users/:id", public)]
async fn get_user() -> &'static str {
    "user handler — path param extraction lands once #[shacore::api]
     grows extractor support"
}
```

**The one thing to internalize**: depend on `shacore` (the facade), never
on `shacore-api`/`shacore-macro` directly. `#[shacore::api]`'s
generated code references `::shacore::api::axum::...` — a path that only
resolves through the facade. This isn't a style preference, it's a hard
requirement documented on the macro itself.

## Shape 2: a microservices workspace

This is the more interesting case, and it's worth noting: **it's the
exact same pattern this repository already uses for its own `examples/`
directory.** If you've looked at how `shacore` itself is laid out
(`examples/mvp-api-service`, `examples/tier2-hotel-booking`,
`examples/tier3-ecommerce-platform`, plus the root `docker-compose.yml` and `k8s/`), you've already seen the template — that's not a coincidence,
it's meant to double as one.

```
my-platform/
├── Cargo.toml                    # [workspace], not a package
├── docker-compose.yml            # infra + every service, for local dev
├── k8s/
│   ├── base/
│   └── overlays/{dev,production}/
├── services/
│   ├── users-service/
│   │   ├── Cargo.toml
│   │   └── src/main.rs
│   ├── orders-service/
│   │   ├── Cargo.toml
│   │   └── src/main.rs
│   └── billing-service/
│       ├── Cargo.toml
│       └── src/main.rs
└── shared/
    └── platform-types/           # domain types shared across services
        ├── Cargo.toml
        └── src/lib.rs
```

```toml
# my-platform/Cargo.toml (workspace root — no [package] section)
[workspace]
resolver = "2"
members = ["services/*", "shared/*"]

[workspace.dependencies]
shacore = { version = "0.1", features = ["api"] }
platform-types = { path = "shared/platform-types" }
```

Each service in `services/*` is an ordinary binary crate identical in
shape to Shape 1 above — `shacore = { workspace = true }` in its
`Cargo.toml`, its own `main.rs` calling `Context::from_env` +
`engine::serve`, its own `#[shacore::api]` routes. What the
*workspace* adds on top:

- **One `docker-compose.yml`** brings up shared infra (Postgres, Redis)
  plus every service together — this is what local cross-service testing
  actually needs, and it's the same file shape as this repo's own root
  `docker-compose.yml`.
- **`shared/platform-types`** holds request/response structs, domain
  models, or a shared `sqlx`/DB-row type used by more than one service —
  a plain library crate, no `shacore` dependency of its own required.
- **One `Cargo.lock`** across every service, so there's no version drift
  between `orders-service` and `billing-service` on shared dependencies —
  the same reasoning behind this workspace's own `[workspace.dependencies]`
  version-lockstep policy.
- **`k8s/`** — one overlay per environment as already established, but
  now with one `Deployment`/`Service` pair per microservice rather than
  one. The `k8s/base` pattern from this repo's own manifests generalizes
  directly: duplicate the `Deployment`/`Service`/`ConfigMap` set per
  service, parameterized by service name and port.

### How `shacore dev` and `shacore run` map onto this workspace shape

`shacore dev` starts local infrastructure via `docker compose up -d`, and
`shacore run` discovers and runs **every binary crate in the workspace
together**, assigning each its own `SHACORE_BIND_ADDR` and prefixing logs
by service name — analogous to how `encore run` brings up every service in
an Encore app together. Services should read `Context::from_env` and bind
`ctx.config().bind_addr` rather than hardcoding a port.

## On the `encore.dev/api`-style import convention

Encore's TypeScript SDK exposes each runtime concern as its own import
path — `encore.dev/api`, `encore.dev/config`, `encore.dev/cron`, etc. The
closest Rust equivalent isn't a literal package-per-concern (Cargo doesn't
have scoped sub-packages the way npm does) — it's a consistent module path
off one facade crate (`shacore::core`, `shacore::api`).

Today `shacore` exposes `shacore::core` (including `shacore::core::config`
and `shacore::core::appconfig`) and `shacore::api`, while the five
infrastructure crates (`shacore-storage`, `shacore-sqldb`, `shacore-cache`,
`shacore-cron`, `shacore-pubsub`) remain separate `publish = false`
workspace crates used directly by path in the examples.
