# Shacore app structure

How to lay out a shacore application on disk, from a one-file service to a
large fleet of grouped services, and how the tooling keeps you honest.

The guide has one idea at its centre: **Cargo is the only manifest.** There
is no shacore-specific project file to learn. An application is a Cargo
package or a Cargo workspace; a service is a binary package inside it that
uses `shacore`; everything else is directories and conventions that
`shacore check` can verify.

- [Vocabulary](#vocabulary)
- [Naming](#naming)
- [Tier 1: a single-service application](#tier-1-a-single-service-application)
- [Tier 2: one directory per service](#tier-2-one-directory-per-service)
- [Tier 3: larger applications with grouped services](#tier-3-larger-applications-with-grouped-services)
- [Deciding where a boundary belongs](#deciding-where-a-boundary-belongs)
- [Services talking to each other](#services-talking-to-each-other)
- [Who owns the data](#who-owns-the-data)
- [Configuration and secrets](#configuration-and-secrets)
- [From source tree to running system](#from-source-tree-to-running-system)
- [Growing an application](#growing-an-application)
- [The rules, and `shacore check`](#the-rules-and-shacore-check)

## Vocabulary

| Term | Meaning |
| --- | --- |
| **Application** | Everything that makes up one backend, kept in one repository subtree. The root holds a `Cargo.toml`: a plain package (tier 1) or a `[workspace]` (tiers 2 and 3). |
| **Service** | A Cargo package with a binary target that depends on `shacore`. It is the unit you build, containerise, deploy and scale, and it owns its routes, its data and its jobs. |
| **Group** | A plain directory that collects related services (`services/commerce/`). It has no code, no manifest and no runtime meaning; it exists so people can find things. |
| **Shared crate** | A library package used by several services, for example request/response types. It is not a service and holds no state. |

A service is recognised by Cargo metadata, not by a marker file: a
workspace package that has a `bin` target and depends on any shacore crate.
A package can also opt in explicitly with

```toml
[package.metadata.shacore]
service = "user-events"   # optional: names the service independently of the package
```

## Naming

Service names are used as DNS labels (service discovery, Kubernetes object
names), as environment-variable stems (`SHACORE_SERVICE_<NAME>_URL`) and as
directory names, so one strict rule covers them all:

- lowercase letters, digits and hyphens;
- starts with a letter;
- does not end with a hyphen, and has no two hyphens in a row;
- at most 63 characters.

`user_events` is therefore not a service name; `user-events` is. When a
Cargo package name has to differ (Cargo allows underscores), set
`[package.metadata.shacore] service` as shown above. The rule is
implemented once, in `shacore_core::naming`, and shared by the CLI, the
scaffolder and the runtime clients, so they cannot disagree.

Directories are named after the service they hold. Group directories follow
the same rule as service names.

## Tier 1: a single-service application

Start here. A new application should normally be one service: function
calls and database transactions are cheaper to change than network
interfaces, and directories already give you all the organisation you need.

```
bookshop/
├── Cargo.toml              # a plain package, depends on `shacore`
├── src/
│   ├── main.rs             # start-up: telemetry, config, engine::serve
│   ├── catalog/            # one directory per capability
│   │   ├── mod.rs          # #[shacore::service(name = "catalog")] mod routes { ...handlers... }
│   │   └── store.rs        # SQL for this capability
│   ├── checkout/
│   │   ├── mod.rs
│   │   └── store.rs
│   └── fulfilment/
│       ├── mod.rs
│       └── jobs.rs         # cron jobs and pub/sub subscribers
├── migrations/             # SQL migrations, owned by this service
├── config/
│   ├── default.toml        # non-secret settings
│   └── production.toml
├── tests/                  # integration tests
└── .env.example            # placeholders only, never real secrets
```

Guidelines:

- **Organise by capability, not by technical layer.** `catalog/` and
  `checkout/` mean something to a newcomer; `handlers/`, `models/` and
  `database/` do not, and splitting by layer makes every feature touch
  every directory.
- **Wrap a capability's handlers in an inline module marked
  `#[shacore::service(name = "...")]`** when you want them grouped in the
  generated API documentation and client (the macro needs an inline
  `mod routes { ... }`, not a `mod routes;` file module). It is
  documentation structure only; it does not create a network boundary.
- **Keep `main.rs` thin.** It wires configuration, telemetry, storage,
  database, cache and the engine together; behaviour lives in the
  capability modules.
- Checkout and stock reservation that must succeed or fail together
  belong in **one** service so one database transaction covers them.

`shacore check` accepts exactly one service at the application root.

## Tier 2: one directory per service

Move to this shape when a capability earns its own boundary (see
[Deciding where a boundary belongs](#deciding-where-a-boundary-belongs)).
The root becomes a Cargo workspace and every service gets a directory under
`services/`.

```
bookshop/
├── Cargo.toml                  # [workspace]; members = ["services/*", "shared/*"]
├── Cargo.lock                  # one lock file for the whole application
├── docker-compose.yml          # local infrastructure plus every service
├── k8s/                        # shared manifests; one entry per service
├── services/
│   ├── storefront/             # the main service from tier 1
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   ├── migrations/         # storefront's schema, storefront's alone
│   │   └── config/
│   └── parcel-labels/          # a new service with a different failure profile
│       ├── Cargo.toml
│       ├── src/
│       ├── migrations/
│       └── config/
└── shared/
    └── bookshop-types/         # library crate: shared request/response types
        ├── Cargo.toml
        └── src/lib.rs
```

```toml
# bookshop/Cargo.toml
[workspace]
resolver = "2"
members = ["services/*", "shared/*"]

[workspace.dependencies]
shacore = { version = "0.1", features = ["api"] }
bookshop-types = { path = "shared/bookshop-types" }
```

Rules of this tier:

- Each service is an ordinary tier-1 service in its own directory,
  with its own `migrations/`, `config/` and tests. `shacore = { workspace = true }`.
- Services **cannot be nested**: a service directory never contains another
  service. The directory tree is a partition of the application.
- `shared/` crates carry types and pure helpers only. If a shared crate
  grows behaviour, state or its own routes, it is a service in disguise.
- Infrastructure that serves the whole application (`docker-compose.yml`,
  `k8s/`, CI) lives at the root.

`shacore app create <name>` scaffolds this shape: a workspace with a first
service in `services/<name>/`; run inside an existing application it adds
another one.

## Tier 3: larger applications with grouped services

With dozens of services a flat `services/` directory stops being
navigable. Add **one** level of group directories:

```
marketplace/
├── Cargo.toml
├── services/
│   ├── commerce/               # group: no Cargo.toml, no code
│   │   ├── orders/
│   │   ├── payments/
│   │   └── pricing/
│   ├── identity/
│   │   ├── accounts/
│   │   └── sessions/
│   ├── messaging/
│   │   ├── email-dispatch/
│   │   └── templates/
│   └── search/                 # ungrouped services are fine next to groups
├── shared/
│   ├── api-types/
│   └── money/
├── k8s/
└── docker-compose.yml
```

```toml
# marketplace/Cargo.toml
[workspace]
resolver = "2"
# List each group; a bare "services/*/*" would also match src/ directories
# of ungrouped services such as services/search/src.
members = [
    "services/commerce/*",
    "services/identity/*",
    "services/messaging/*",
    "services/search",
    "shared/*",
]
```

Rules of this tier:

- A group is purely organisational. Putting services in the same group
  changes nothing about their APIs, deployment or permissions.
- Exactly one group level is allowed: `services/<group>/<service>/`.
  Deeper trees are rejected, because they stop being a map and start being
  a maze.
- Group by the part of the business a team owns, not by technology.
  `commerce` is a good group; `rest-apis` is not.
- Mix freely: grouped and ungrouped services can coexist, and a service can
  move into a group with a `git mv` and a one-line change to `members`.
- Different services may use different crates and feature sets; they only
  share the workspace, its lock file and its toolchain.

## Deciding where a boundary belongs

A service boundary replaces a function call with a network call, a
transaction with eventual consistency, and one deployment with two. Pay for
that only when you get something back.

Create a service when:

- the capability is cohesive: its own vocabulary, operations and data;
- it has a **different failure, scaling or security profile** from its
  neighbours (the label printer talks to a flaky carrier API and must not
  take checkout down with it);
- a different team owns it and wants to release independently.

Keep code together when:

- most changes touch both sides;
- one transaction must cover the operation;
- neither side can do anything useful alone;
- the goal is only tidiness. Directories and modules organise code; they
  do not need a network hop. A `handlers` service, a `logic` service and a
  `database` service would only turn local calls into slow ones.

When unsure, stay in tier 1 and split later; [growing](#growing-an-application)
is mechanical.

## Services talking to each other

There are two styles, and they suit different questions.

**Ask and wait: `ServiceClient`.** Use it when the caller needs the answer
to continue.

```rust
use shacore::clients::{self, ServiceClient};

static LABELS: ServiceClient = ServiceClient::new("parcel-labels");

async fn buy_label(order_id: u64) -> Result<String, clients::reqwest::Error> {
    LABELS
        .post(&format!("/labels/{order_id}"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await
}
```

`ServiceClient::new` is `const`, so clients are `static`s, and all of them
share one connection pool. The service name is validated at compile time.
The address comes from the environment (`SHACORE_SERVICE_PARCEL_LABELS_URL`),
never from source; call `LABELS.check()` at start-up to fail fast. Redirects
are never followed, paths cannot change the target host, and timeouts are
bounded. Details are in the `shacore_api::clients` module docs and in
`SECURITY.md`.

**Announce and move on: events.** Use pub/sub when the caller's response
does not depend on the reaction. The order service publishes
`order-placed`; the label, email and analytics services each react on their
own schedule, and a new consumer needs no change to the publisher.
Delivery can repeat, so make handlers idempotent.

Cautions that apply to both:

- A long chain of synchronous calls makes a request depend on every
  service in the chain. Ordered events that imitate calls get you eventual
  consistency without independence. If two services must always change
  together, they are probably one service.
- A database commit and an event publish are two operations. If both must
  succeed together, design for the gap between them (for example by
  recording the event in the same transaction and publishing from that
  record). shacore does not ship an outbox helper yet.

## Who owns the data

- **Every table has exactly one owner**: the service whose `migrations/`
  directory creates it. Only the owner writes to it.
- Other services get at the data through the owner's API or by reacting to
  its events, never by reaching into its tables.
- A shared database connection can be a pragmatic step for reporting or a
  gradual migration. If you do it, write down who owns migrations and who
  may write, make other services read-only, and expect that schema changes
  will now ripple past the owner's API.
- If reporting queries start to compete with transactional work, give the
  reporting service its own read model, fed by events. Reports may lag;
  orders stop being slowed down.

## Configuration and secrets

- Each service has its own `config/default.toml` and
  `config/<environment>.toml` for **non-secret** settings, read with
  `shacore_core::appconfig`.
- Secrets (JWT signing key, database and cache URLs, storage credentials,
  other services' addresses when they embed tokens) come from the
  environment, injected by your platform. They never appear in TOML files,
  images or the repository; `.env.example` holds placeholders only.
- Settings that vary per deployment, including every
  `SHACORE_SERVICE_<NAME>_URL`, are environment variables so one image can
  run anywhere.

## From source tree to running system

- **One service, one binary, one container image.** Scale and restart
  services independently.
- Local development: `docker-compose.yml` at the root brings up
  infrastructure (Postgres, Redis) and the services; each service reads its
  neighbours' addresses from `SHACORE_SERVICE_*_URL`.
- Kubernetes: shared manifests under `k8s/`, one Deployment and Service per
  service, with the neighbour addresses set in each Deployment's
  environment. Overlays hold per-environment differences.
- Edge routing, TLS and the public hostname are your ingress's job. Each
  service still applies its own security headers, body limits, rate
  limiting and authentication, so a mistake at the edge is not the only
  line of defence.
- Running several services inside one process is **not supported yet**; a
  service is a process.

## Growing an application

1. **Tier 1 to tier 2.** Create `services/`, `git mv` the package into
   `services/<name>/`, turn the root `Cargo.toml` into a `[workspace]` with
   `members = ["services/*", "shared/*"]`, then `shacore app create <new>`
   for the new service. Move shared types into `shared/`.
2. **Tier 2 to tier 3.** `git mv services/orders services/commerce/orders`
   and list the group in `members`. Nothing about the services changes.
3. **Splitting a service.** Create the new service, move the capability's
   module and its tables' migrations with it, replace direct calls with a
   `ServiceClient` or an event, then remove the old code. Do it in that
   order so each step compiles and passes tests.

Run `shacore check` after each step.

## Worked examples

One runnable project per tier lives under `examples/`. Each follows this guide exactly
(`shacore check` passes on all three), keeps `src/main.rs` short, and lists only
`shacore` as a dependency apart from the infrastructure crates it uses.

| Tier | Project | Services |
| --- | --- | --- |
| 1 | [`examples/tier1-todo-app`](examples/tier1-todo-app) | `todo-app` |
| 2 | [`examples/tier2-hotel-booking`](examples/tier2-hotel-booking) | `rooms`, `guests`, `bookings` (+ `shared/hotel-common`) |
| 3 | [`examples/tier3-ecommerce-platform`](examples/tier3-ecommerce-platform) | `identity/accounts`, `commerce/catalog`, `commerce/orders`, `backoffice/dashboard`, `gateway` (+ `shared/shop-common`) |

Tiers 2 and 3 also keep an `app.toml` at the root: a plain overview of the services,
ports and roles for the people reading the project (Rust does not read it).
Every route in them is private unless it says `public`.

## The rules, and `shacore check`

`shacore check [path]` reads the application with `cargo metadata` and
reports violations. Errors fail the command (use it in CI); warnings do not.

| Rule | Severity | What it enforces |
| --- | --- | --- |
| `service-name` | error | Service names follow the [naming rule](#naming); the message suggests a valid spelling. |
| `duplicate-service` | error | No two services share a name. |
| `nested-service` | error | A service directory never lies inside another service's directory. |
| `layout` | error | A service is at the root (only if it is the sole service), at `services/<name>/`, or at `services/<group>/<name>/`; group names follow the naming rule. |
| `facade-only` | error | Application packages depend on `shacore`, not directly on `shacore-api`, `shacore-macro` or `shacore-core`. |
| `dir-name` | warning | A service's directory is named after the service. |
| `no-services` | warning | The application contains no recognisable service. |

```yaml
# CI step
- run: cargo install shacore-cli --locked && shacore check
```

**What the tool does not check (yet):** data ownership, call cycles between
services, whether a boundary is a good idea, and that `members` globs list
every service. These are review topics, and the rules above are the part a
machine can verify without guessing.

`shacore app create` produces layouts that pass `shacore check`, and the
test-suite of the shacore CLI verifies that for fresh scaffolds and for all
three tiers.
