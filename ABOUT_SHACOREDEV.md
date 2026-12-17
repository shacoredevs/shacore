# About shacore.dev

> **shacore: the Rust-native engine for the agentic and cloud era.**
> Describe your system once, in Rust, and let the compiler derive the APIs, the
> infrastructure, the clients and the guard rails, for the services, agents, devices and
> simulations you build.

> **Editing note.** Items marked `[TO BE FILLED]` are facts only the maintainers know
> (names, handles, addresses, sponsors). They are deliberately left blank rather than
> guessed. Replace them before publishing this page. Everything else describes the
> project as it exists in this repository today.

---

## Contents

1. [Overview](#1-overview)
2. [Why shacore exists](#2-why-shacore-exists)
3. [Mission, vision and objectives](#3-mission-vision-and-objectives)
4. [Core values](#4-core-values)
5. [What exists today, and what does not](#5-what-exists-today-and-what-does-not)
6. [The domains shacore is built to serve](#6-the-domains-shacore-is-built-to-serve)
7. [Architecture principles](#7-architecture-principles)
8. [Roadmap](#8-roadmap)
9. [Who is behind shacore.dev](#9-who-is-behind-shacoredev)
10. [Contributing](#10-contributing)
11. [Sponsors and supporters](#11-sponsors-and-supporters)
12. [Links and social channels](#12-links-and-social-channels)
13. [Support and contact](#13-support-and-contact)
14. [Security](#14-security)
15. [License and trademarks](#15-license-and-trademarks)
16. [Documentation map](#16-documentation-map)
17. [FAQ](#17-faq)

---

## 1. Overview

**shacore.dev** is an open-source project to build a unified, Rust-native platform for
software that has to be *correct, fast and operable*: backend services first, and then
the wider family of systems that modern engineering teams and autonomous agents build and
run.

Today shacore ships as a **backend framework**: an HTTP engine, a procedural-macro layer,
a developer CLI and a set of infrastructure primitives (object storage, Postgres, cache,
scheduled jobs, pub/sub). It follows the *Infrastructure-from-Code* idea (the application
source is the single description of the system), but reimplements it with Rust's
compile-time guarantees: macros extract API and infrastructure metadata while the program
compiles, instead of relying on external static analysis of a dynamic language.

The long-term goal is larger. shacore is designed to grow from "a backend framework" into
a **foundation for AI and agentic systems, cloud engineering and cloud operations,
embedded systems, robotics and IoT, game engines, and quantum-classical computing**, all
sharing one kernel, one set of conventions and one safety culture.

| | |
| --- | --- |
| **Project** | shacore (workspace of `shacore-*` crates and the `shacore` CLI) |
| **Organisation** | shacore.dev, GitHub organisation `shacoredevs` |
| **Primary language** | Rust (2021 edition, stable toolchain) |
| **Licence** | MIT **or** Apache-2.0, at your option |
| **Current version** | 0.1.0 (pre-release, not yet on crates.io) |
| **Repository** | <https://github.com/shacoredevs/shacore> |
| **Website** | <https://shacore.dev> |

## 2. Why shacore exists

Three shifts are changing what "backend engineering" means:

1. **Agents are becoming users and builders.** Software is increasingly called, and even
   written and operated, by AI agents. Agents need APIs that are *typed, self-describing
   and safe by default*, because a machine will not notice the forgotten auth check that a
   human reviewer might. Machine-readable contracts (OpenAPI, generated SDKs, explicit
   permissions) are first-class in shacore, not an afterthought.
2. **Cloud engineering is moving from configuration to intent.** Teams are tired of
   hand-written YAML drifting from the code it describes. When the code declares what it
   needs, the platform can derive manifests, wiring and guard rails from it.
3. **Software now spans the whole stack.** One organisation may ship a web API, a fleet of
   devices, a simulation, a game server and an optimiser. Each normally brings its own
   tools, conventions and security story. A shared Rust kernel reduces the gap.

Rust is the right foundation because memory safety, fearless concurrency, small
footprints and predictable performance matter equally on a cloud node, a microcontroller
and a game server, and because its type system and macros let us move checks from
runtime to compile time.

## 3. Mission, vision and objectives

### Mission

> To make it simple to build **secure, reliable and observable systems**, for people and
> for AI agents alike, by turning ordinary Rust code into the single source of truth for
> how those systems behave and run.

### Vision

> A world where one coherent, open, memory-safe toolkit takes an idea from a laptop to
> the cloud, the edge, the factory floor, the game world and the quantum accelerator,
> with security and operability built in rather than bolted on.

### Objectives

| # | Objective | How we know we are succeeding |
| --- | --- | --- |
| 1 | **Be the best way to write a Rust backend** with secure defaults and very little boilerplate. | A new service reaches a protected, documented, deployable endpoint in minutes; `shacore` is the only dependency it needs. |
| 2 | **Make systems legible to machines.** Generated OpenAPI, typed SDKs and explicit permissions for agents and tools. | Every route is described automatically; SDKs are generated, not hand-written. |
| 3 | **Close the gap between code and cloud.** Derive deployment manifests and provisioning from declared infrastructure. | `shacore-cloud` emits manifests that match the hand-written reference in `k8s/`. |
| 4 | **Extend the same kernel to new domains**: AI/agent runtime, IoT and embedded, robotics, game servers, quantum-classical workloads. | Each domain crate is documented, tested and independently publishable before it is exposed through the facade. |
| 5 | **Earn trust through evidence.** Every security and reliability claim points at a test. | The "verified / not verified" lists in `SECURITY.md` and `PRODUCTION.md` stay honest and keep shrinking. |
| 6 | **Build a healthy open-source community** that outlives any single maintainer or company. | Multiple independent maintainers, a public roadmap and a contributor ladder. |

## 4. Core values

1. **Honesty over hype.** We document what is *not* verified as prominently as what is.
   A stub that prints "not implemented" looks finished from `--help` while doing nothing,
   so we do not ship it. Scaffolds are labelled as scaffolds.
2. **Secure by default.** Routes are private unless explicitly `public`. Misconfiguration
   stops start-up instead of silently weakening security. Errors never echo secrets.
3. **Evidence-backed claims.** If the docs say a protection exists, a test proves it, and
   important tests are mutation-checked to confirm they can actually fail.
4. **Cargo is the only manifest.** No proprietary project file, no lock-in. A shacore app
   is an ordinary Cargo package or workspace.
5. **Domain inversion and screaming architecture.** Every domain crate depends inward on
   the shared kernel, never on its siblings. Enabling one domain never drags in the rest.
6. **Small surface, deep guarantees.** One facade crate for users; compile-time checks
   instead of conventions to remember.
7. **Transparent tooling.** Explicit commands over invisible daemons: you can read and
   edit what `shacore dev` brings up.
8. **Open by default.** Permissive dual licence, public roadmap, public design notes,
   no telemetry decisions made on users' behalf.
9. **Respect for contributors and users.** Kind, precise communication. Beginners are
   first-class: the examples are heavily commented on purpose.

## 5. What exists today, and what does not

shacore is **pre-release**. This table is the authoritative short version; the root
[`README.md`](./README.md), [`PRODUCTION.md`](./PRODUCTION.md) and [`SECURITY.md`](./SECURITY.md)
hold the detail.

| Area | Crate / tool | Status |
| --- | --- | --- |
| HTTP engine, macros, OpenAPI, auth, CSRF, rate limits, metrics | `shacore-api`, `shacore-macro`, `shacore-core` | **Working**, with automated tests and live runs |
| Developer CLI: `app create`, `dev`, `run`, `build`, `sdk` (TypeScript), `check` | `shacore-cli` | **Working** |
| Object storage (S3/GCS/Azure/local), Postgres, cache, cron, pub/sub | `shacore-storage`, `-sqldb`, `-cache`, `-cron`, `-pubsub` | **Working**, `publish = false`; cloud providers not yet exercised against real services |
| Example applications (single service, multi-service, grouped platform with gateway) | `examples/` | **Working** with smoke scripts |
| Container, Kubernetes and CI/CD assets | `Dockerfile`, `k8s/`, `.github/workflows/` | **Written, not yet exercised** on a real registry or cluster |
| Quantum-classical engine | `shacore-corexx` | **Scaffold** (planned: QUBO, VQE loop, wgpu/SIMD) |
| AI/agent runtime, vector store | `shacore-ai` | **Scaffold** |
| Low-latency networking (gRPC/QUIC) | `shacore-net` | **Scaffold** |
| Game server and state replication | `shacore-game` | **Scaffold** |
| Edge / embedded primitives | `shacore-iot` | **Scaffold** |
| Cloud provisioning and `shacore deploy` | `shacore-cloud` | **Scaffold** |

Known limitations (per-process rate limiting, stateless JWTs, readiness checks that are
still a stub, TypeScript-only SDKs, and others) are listed openly in the security and
production documents. They are the roadmap, not secrets.

## 6. The domains shacore is built to serve

Each domain below will ship as its own crate behind a feature flag on the `shacore`
facade, only once it is independently documented, tested and publishable.

### 6.1 Backend and API engineering (today)
Typed routes, private-by-default authorisation, structured errors, validation, OpenAPI
and generated clients, plus storage, database, cache, scheduling and eventing.

### 6.2 AI and agents (`shacore-ai`)
An LLM orchestration layer, vector store abstraction and an **agent tool runtime**:
exposing a service's operations as safely-scoped tools, with permissions, quotas, audit
trails and human-approval hooks. The same machine-readable contracts that generate SDKs
can describe tools to an agent.

### 6.3 Cloud and cloud operations (`shacore-cloud`)
Infrastructure-from-Code: declared dependencies (a database, a topic, a bucket) become
manifests, secrets references and deployment plans. A future `shacore deploy` replaces
manual `kustomize`/`kubectl` steps, with agent-assisted operations (diagnose, explain,
propose a change) that keep a human in the approval loop.

### 6.4 Embedded systems, IoT and robotics (`shacore-iot`)
`no_std`-friendly primitives for constrained devices, device-to-cloud protocols,
telemetry, over-the-air update patterns and a path to robotics control loops, all sharing
types and conventions with the cloud services they talk to.

### 6.5 Game development and real-time simulation (`shacore-game`, `shacore-net`)
Authoritative game servers, state replication and low-latency binary messaging over QUIC
and gRPC, so multiplayer backends and simulation services follow the same operational
model as any other service.

### 6.6 Quantum-classical computing (`shacore-corexx`)
A hybrid engine for optimisation workloads (QUBO formulations, variational loops with a
classical optimiser) with GPU/SIMD acceleration, exposed to applications as ordinary
services.

## 7. Architecture principles

- **Facade crate:** applications depend only on `shacore`. Domains are opt-in features.
- **Shared kernel:** `shacore-core` holds context, configuration, telemetry and error
  handling. Domain crates depend inward on it, never on each other.
- **Compile-time metadata:** macros register routes, auth handlers and service tags;
  the same metadata feeds OpenAPI, SDKs, `shacore check` and (later) the cloud generator.
- **Three layout tiers**, verified by `shacore check`: a single service, one directory
  per service, and grouped services for large applications (see
  [`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md)).
- **Lockstep versioning** across crates, one lock file, one toolchain.

## 8. Roadmap

Dates are intentionally omitted; phases are ordered by dependency, not by calendar.

**Phase 1: Foundation (current).** Harden `shacore-api` and the CLI; verify the
unverified paths (CI on GitHub, Docker image builds, Kubernetes manifests, real cloud
storage); publish `shacore-core`, `-macro`, `-api`, `shacore` and `shacore-cli` to
crates.io; real `/readyz` dependency tracking.

**Phase 2: Platform.** Publish infrastructure primitives through the facade; asymmetric
JWT keys and refresh flow; distributed rate limiting; more SDK languages; `shacore build
docker`; `--watch` mode and a local dashboard; first `shacore-cloud` manifest generator.

**Phase 3: Agents and cloud automation.** `shacore-ai` agent tool runtime with
permissioned tools and audit logs; vector store backends; `shacore deploy`; secrets
integration; an MCP server exposing a service's contract to agents.

**Phase 4: Beyond the server.** `shacore-iot` (embedded/`no_std`), `shacore-net`
(QUIC/gRPC), `shacore-game`, `shacore-corexx` (quantum-classical), each released only
when independently tested and documented.

## 9. Who is behind shacore.dev

| Role | Name | Link |
| --- | --- | --- |
| Founder / lead maintainer | `[TO BE FILLED]` | `[GitHub / LinkedIn]` |
| Co-maintainers | `[TO BE FILLED]` | |
| Security contact | `[TO BE FILLED]` | |

The workspace manifest currently credits **"Shacore Contributors"** as the collective
author of the code.

### Contributors

Every person who has had a change merged is a contributor and is credited via the
repository's contributor graph:
<https://github.com/shacoredevs/shacore/graphs/contributors>.
Consider adopting the [all-contributors](https://allcontributors.org) convention so that
documentation, design, testing, review and community work are recognised alongside code.

## 10. Contributing

Contributions of every kind are welcome: code, tests, documentation, examples, bug
reports, security reviews and design feedback.

1. **Start with the docs.** [`GETTING_STARTED.md`](./GETTING_STARTED.md) and
   [`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md).
2. **Open an issue first** for anything larger than a small fix, so the approach can be
   agreed before work begins.
3. **Run the same gate as CI** before pushing:

   ```bash
   cargo fmt --all
   cargo clippy --workspace --all-targets --all-features -- -D warnings
   cargo check --workspace --all-features
   cargo hack check --workspace --each-feature --no-dev-deps
   cargo test --workspace --all-features
   ```
4. **Back claims with tests.** A new security or reliability claim in the docs needs a
   test that would fail if the claim were false.
5. **Be honest in docs.** If something is unverified, say so.
6. **Licensing.** Unless you state otherwise, contributions are licensed under the
   project's MIT OR Apache-2.0 terms.

A formal `CONTRIBUTING.md` and `CODE_OF_CONDUCT.md` are recommended next steps (see
[`SHACORE_ORGANIZATION_PLAN.md`](./SHACORE_ORGANIZATION_PLAN.md)).

## 11. Sponsors and supporters

shacore is independent open-source software. Sponsorship funds maintainer time,
security reviews, CI infrastructure and community programmes. Funding details and tiers
are in [`SHACORE_BUSINESS_PLAN.md`](./SHACORE_BUSINESS_PLAN.md).

| Tier | Sponsor | Since |
| --- | --- | --- |
| Founding sponsors | `[TO BE FILLED]` | |
| Organisation sponsors | `[TO BE FILLED]` | |
| Individual supporters | `[TO BE FILLED]` | |

- **Sponsor:** `[GitHub Sponsors / Open Collective link: TO BE FILLED]`
- Sponsors never gain control over the roadmap or the licence; see the governance
  section of the organisation plan.

## 12. Links and social channels

| Channel | Link |
| --- | --- |
| Website | <https://shacore.dev> |
| GitHub organisation | <https://github.com/shacoredevs> |
| Main repository | <https://github.com/shacoredevs/shacore> |
| Documentation site | `[TO BE FILLED]` |
| crates.io | `[TO BE FILLED: after first publish]` |
| Discord / Matrix / forum | `[TO BE FILLED]` |
| X / Twitter | `[TO BE FILLED]` |
| LinkedIn | `[TO BE FILLED]` |
| YouTube | `[TO BE FILLED]` |
| Blog / newsletter | `[TO BE FILLED]` |

## 13. Support and contact

| Need | Where |
| --- | --- |
| Bug or feature request | GitHub Issues on the main repository |
| Questions and discussion | GitHub Discussions, or the community chat `[TO BE FILLED]` |
| **Security vulnerability** | **Private** report only. Never a public issue. See [`SECURITY.md`](./SECURITY.md). Acknowledgement target: 3 business days. |
| General contact | `[TO BE FILLED: e.g. hello@shacore.dev]` |
| Security contact | `[TO BE FILLED: e.g. security@shacore.dev]` |
| Sponsorship and partnerships | `[TO BE FILLED: e.g. partners@shacore.dev]` |
| Press and media | `[TO BE FILLED]` |

Community support is best-effort. Commercial support options are described in the
business plan and are not yet available.

## 14. Security

Security is a headline feature, not a footnote. In short:

- Private-by-default routes that fail closed at start-up.
- Body limits, timeouts, security headers, panic containment and error redaction on every
  service without writing code.
- Argon2id password hashing, HS256 JWT with `alg:none` rejected, CSRF protection,
  SSRF-safe service-to-service calls and secrets that never appear in logs or errors.
- `cargo audit` and `cargo deny` in CI.
- **No third-party security audit has been performed yet.** The test suite is evidence,
  not certification.

Full threat model: [`SECURITY.md`](./SECURITY.md).

## 15. License and trademarks

Code is dual-licensed under **MIT** or **Apache-2.0**, at your option
([`LICENSE-MIT`](./LICENSE-MIT), [`LICENSE-APACHE`](./LICENSE-APACHE)).
The names "shacore" and "shacore.dev" and the project logos are intended to identify the
official project. A trademark policy `[TO BE FILLED]` should be published so that forks
and commercial offerings can be named without confusion.

## 16. Documentation map

| Document | Purpose |
| --- | --- |
| [`README.md`](./README.md) | Workspace overview, build and CI |
| [`GETTING_STARTED.md`](./GETTING_STARTED.md) | Step-by-step tutorial |
| [`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md) | App layout tiers and `shacore check` rules |
| [`PROJECT_STRUCTURES.md`](./PROJECT_STRUCTURES.md) | Minimal single-service and workspace shapes |
| [`CLI_DESIGN.md`](./CLI_DESIGN.md) | CLI scope and rationale |
| [`SECURITY.md`](./SECURITY.md) | Threat model and limits |
| [`PRODUCTION.md`](./PRODUCTION.md) | Checklist, env vars, verified vs unverified |
| [`CLOUD.md`](./CLOUD.md) | Containers, Kubernetes, CD |
| [`SHACORE_BUSINESS_PLAN.md`](./SHACORE_BUSINESS_PLAN.md) | Sample business plan |
| [`SHACORE_ORGANIZATION_PLAN.md`](./SHACORE_ORGANIZATION_PLAN.md) | Sample organisation and governance plan |

## 17. FAQ

**Is shacore only a web framework?**
Today, yes. That is the MVP and the part that is real. The architecture and the
roadmap are designed so the same kernel can serve agents, cloud operations, embedded and
IoT, robotics, games and quantum-classical workloads. Those domains exist as labelled
scaffolds until they are ready.

**Is it production-ready?**
Not yet. It is pre-release; read [`PRODUCTION.md`](./PRODUCTION.md) for exactly what has
and has not been verified.

**How is it different from Encore?**
It is inspired by Encore's infrastructure-from-code idea, but it is Rust-native, uses
compile-time macros rather than external static analysis, is Apache/MIT licensed, and has
no required cloud control plane or daemon.

**Will it always be open source?**
The core framework is committed to remaining open under MIT/Apache-2.0. Any commercial
offering is intended to sit *around* it (hosting, support, enterprise add-ons), not to
take features away from it. See the business plan.

**Do you collect telemetry?**
No. Whether shacore should ever collect usage data is a product and privacy decision that
would be made publicly, and opt-in.

**Can AI agents use shacore?**
That is a design goal: typed, self-describing APIs and explicit permissions are exactly
what agents need. A dedicated agent tool runtime is planned for `shacore-ai`.
