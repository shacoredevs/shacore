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
(`shacore-workspace/examples/mvp-api-service`,
`.../quantum-portfolio-api`, one shared `docker-compose.yml` and `k8s/` at
the root), you've already seen the template — that's not a coincidence,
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

### A forward-looking note on `shacore dev`

`shacore-cli`'s `dev` command is still a TODO (see the CLI's own docs),
but this workspace shape has a real implication for it worth recording
now, before that command gets built: **it needs to discover and run every
binary crate in the workspace that depends on `shacore`, not just one** —
analogous to how `encore run` brings up every service in an Encore app
together. Building `shacore dev` against a single-binary assumption first
and retrofitting multi-service support later would likely mean revisiting
its whole design. Worth deciding this *before* implementation starts, not
after.

## On the `encore.dev/api`-style import convention

Encore's TypeScript SDK exposes each runtime concern as its own import
path — `encore.dev/api`, `encore.dev/config`, `encore.dev/cron`, etc. The
closest Rust equivalent isn't a literal package-per-concern (Cargo doesn't
have scoped sub-packages the way npm does) — it's a consistent module path
off one facade crate: `shacore::api`, and eventually `shacore::cron`,
`shacore::pubsub`, `shacore::storage::sqldb`, following the same shape.

Worth flagging honestly: `shacore::core::config` currently nests `Config`
under `core` rather than exposing it as a flat `shacore::config`, which is
a small inconsistency with that eventual convention. I'm **not**
renaming it right now — doing that as a one-off before any of `cron`,
`pubsub`, or `storage` exist would be churn justified by a pattern that
doesn't have enough real examples yet to be sure it's right. Revisit this
naming question as a deliberate decision once 2-3 more domain crates
actually exist, not before.
