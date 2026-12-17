# About shacore.dev

> **shacore: a Rust-native, secure-by-default backend framework with infrastructure-from-code.**
> Describe your service once, in Rust, and let the compiler derive the routes, the
> OpenAPI contract, the client SDK and the production guard rails.

> **Editing note.** Items marked `[TO BE FILLED]` are facts only the maintainers know
> (names, handles, addresses, sponsors). They are deliberately left blank rather than
> guessed. Replace them before publishing this page. Everything else describes the MVP
> as it exists in this repository today.

---

## Contents

1. [Overview](#1-overview)
2. [Why shacore exists](#2-why-shacore-exists)
3. [Mission, vision and objectives](#3-mission-vision-and-objectives)
4. [Core values](#4-core-values)
5. [What exists today](#5-what-exists-today)
6. [Architecture principles](#6-architecture-principles)
7. [Who is behind shacore.dev](#7-who-is-behind-shacoredev)
8. [Contributing](#8-contributing)
9. [Sponsors and supporters](#9-sponsors-and-supporters)
10. [Links and social channels](#10-links-and-social-channels)
11. [Support and contact](#11-support-and-contact)
12. [Security](#12-security)
13. [License and trademarks](#13-license-and-trademarks)
14. [Documentation map](#14-documentation-map)
15. [FAQ](#15-faq)

---

## 1. Overview

**shacore.dev** is an open-source project building a Rust-native backend framework that
is **secure by default, typed end to end, and honest about what is verified**.

Inspired by the *Infrastructure-from-Code* model, shacore uses Rust procedural macros
(`#[shacore::api]`, `#[shacore::auth]`, `#[shacore::service]`, `#[shacore::main]`) to
collect route and contract metadata at compile time and expose an Axum/Hyper HTTP engine
with production hardening, OpenAPI 3 generation, TypeScript client generation, and a
developer CLI (`shacore`).

| | |
| --- | --- |
| **Project** | shacore (`shacore`, `shacore-core`, `shacore-macro`, `shacore-api`, `shacore-cli`, and workspace infrastructure primitives) |
| **Organisation** | shacore.dev, GitHub organisation `shacoredevs` |
| **Primary language** | Rust (2021 edition, stable toolchain) |
| **Licence** | MIT **or** Apache-2.0, at your option |
| **Current version** | 0.1.0 (pre-release, preparing MVP crates for crates.io) |
| **Repository** | <https://github.com/shacoredevs/shacore> |
| **Website** | <https://shacore.dev> |

## 2. Why shacore exists

Building production Rust web services usually requires wiring together a dozen crates and
remembering every security and operational safeguard by hand: body limits, timeouts,
security headers, panic containment, error redaction, rate limiting, CSRF, JWT checks,
request IDs, metrics, OpenAPI generation, and workspace layout rules.

shacore turns those decisions into safe defaults:

- **One facade dependency (`shacore`).** Applications depend on `shacore` rather than
  manually aligning `tokio`, `serde`, `axum`, and `tower-http`.
- **Cargo is the only manifest.** There is no proprietary project file to learn or keep
  in sync.
- **Private by default.** A route requires authentication unless explicitly marked
  `public`, and services with private routes fail closed at start-up if no
  `#[shacore::auth]` handler is registered.
- **Contracts from source.** Handler signatures generate an OpenAPI 3 document and a
  dependency-free TypeScript client (`shacore build` / `shacore sdk`).

## 3. Mission, vision and objectives

### Mission

> To make it straightforward to build **secure, reliable and observable Rust backend
> services** by turning ordinary Rust code into the single source of truth for routes,
> contracts and production defaults.

### Vision

> A cohesive, open-source Rust backend stack where safe defaults, typed APIs and
> layout checks are built in from the first endpoint, not bolted on before launch.

### Objectives

| # | Objective | How we measure it |
| --- | --- | --- |
| 1 | **Fast path to a production-hardened Rust API** with minimal boilerplate. | A new service goes from `shacore app create` to a protected, documented endpoint in minutes using only `shacore`. |
| 2 | **Self-describing services.** Compile-time registration, OpenAPI generation and typed client codegen. | Every `#[shacore::api]` route appears in `openapi.json` and the generated TypeScript client. |
| 3 | **Safe defaults with proof.** Security headers, limits, auth guards, CSRF and redaction on or opt-in cleanly. | Every claim in [`SECURITY.md`](./SECURITY.md) maps to an automated test. |
| 4 | **Clear multi-service conventions.** Single-service, per-service and grouped layouts verified by tooling. | `shacore check` and the three tier examples pass end to end. |
| 5 | **Honest status reporting.** Keep what is verified separate from what is not. | [`PRODUCTION.md`](./PRODUCTION.md) stays accurate across releases. |

## 4. Core values

1. **Honesty over hype.** We document what has *not* been verified as clearly as what
   has. We do not ship placeholder CLI commands that print "not implemented".
2. **Secure by default.** Routes are private unless explicitly `public`. Bad
   configuration aborts start-up instead of silently weakening checks. Secrets are never
   logged or echoed in errors.
3. **Evidence-backed claims.** Security and reliability guarantees point to automated
   tests, including mutation-checked tests for critical guards.
4. **Cargo is the only manifest.** No proprietary project file, no lock-in.
5. **Small surface, strong guarantees.** One facade crate for service code; compile-time
   macro checks instead of conventions people forget.
6. **Transparent local tooling.** Explicit commands (`shacore dev`, `shacore run`) over
   hidden background daemons: developers can read and edit `docker-compose.yml`.
7. **Open by default.** Permissive dual licence, zero default CLI telemetry, and
   beginner-friendly examples.

## 5. What exists today

This repository contains the MVP framework crates, the CLI, implemented workspace
infrastructure primitives, runnable examples, and deployment templates. Full verification
notes live in [`PRODUCTION.md`](./PRODUCTION.md) and [`SECURITY.md`](./SECURITY.md).

| Area | Crate / path | Status |
| --- | --- | --- |
| Facade, shared kernel, proc-macros | `shacore`, `shacore-core`, `shacore-macro` | **Working**, MVP publish set |
| HTTP engine, auth, JWT, Argon2id, CSRF, rate limits, metrics, OpenAPI, `ServiceClient` | `shacore-api` | **Working**, MVP publish set |
| Developer CLI (`app create`, `dev`, `run`, `build`, `sdk`, `check`) | `shacore-cli` | **Working**, MVP publish set |
| Object storage, Postgres, cache, cron, pub/sub | `shacore-storage`, `shacore-sqldb`, `shacore-cache`, `shacore-cron`, `shacore-pubsub` | **Working**, `publish = false` (used by path in examples; real cloud storage/cluster runs noted in `PRODUCTION.md`) |
| Reference and tier examples (single service, multi-service, grouped platform + gateway) | `examples/` | **Working** with smoke scripts |
| Container, Kubernetes and CI/CD workflows | `Dockerfile`, `docker-compose.yml`, `k8s/`, `.github/workflows/` | **Written**, not yet exercised on GitHub Actions or a real cluster |

Known limitations (per-process rate limiting, HS256-only stateless JWTs, stub `/readyz`,
TypeScript-only SDKs, and unverified cloud/cluster runs) are documented openly in
[`SECURITY.md`](./SECURITY.md) and [`PRODUCTION.md`](./PRODUCTION.md).

## 6. Architecture principles

- **Facade crate (`shacore`):** Services depend on `shacore`, keeping `shacore-core`,
  `shacore-macro` and `shacore-api` behind one stable surface.
- **Shared kernel (`shacore-core`):** Holds `Context`, `Config`, `appconfig`, naming
  rules, error handling and telemetry/tracing.
- **Compile-time registration:** `#[shacore::api]` and `#[shacore::auth]` emit
  `inventory` metadata at compile time so the router and OpenAPI spec build cleanly with
  no manual route table.
- **Three layout tiers**, verified by `shacore check`: single service, one directory per
  service, and grouped services ([`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md)).
- **Lockstep versioning** across publishable workspace crates, one lock file, one
  toolchain (`rust-toolchain.toml`).

## 7. Who is behind shacore.dev

| Role | Name | Link |
| --- | --- | --- |
| Founder / lead maintainer | `[TO BE FILLED]` | `[GitHub / LinkedIn]` |
| Co-maintainers | `[TO BE FILLED]` | |
| Security contact | `[TO BE FILLED]` | |

The workspace manifest credits **"Shacore Contributors"** as the collective author.

### Contributors

Every person who has had a change merged is credited via the repository's contributor
graph: <https://github.com/shacoredevs/shacore/graphs/contributors>.

## 8. Contributing

Contributions are welcome across code, tests, documentation, examples, bug reports and
security reviews.

1. **Read the guides:** [`GETTING_STARTED.md`](./GETTING_STARTED.md) and
   [`SHACORE_APP_STRUCTURE.md`](./SHACORE_APP_STRUCTURE.md).
2. **Open an issue first** for larger changes so design and scope are aligned early.
3. **Run the CI checks locally** before opening a PR:

   ```bash
   cargo fmt --all
   cargo clippy --workspace --all-targets --all-features -- -D warnings
   cargo check --workspace --all-features
   cargo hack check --workspace --each-feature --no-dev-deps
   cargo test --workspace --all-features
   ```
4. **Back claims with tests.** Any new security or reliability guarantee in docs needs a
   matching automated test.
5. **Keep docs honest.** Note clearly what has and hasn't been exercised against live
   services.
6. **Licensing.** Contributions are dual-licensed under MIT OR Apache-2.0.

## 9. Sponsors and supporters

shacore is independent open-source software. Sponsorship supports maintainer time,
security reviews and CI infrastructure.

| Tier | Sponsor | Since |
| --- | --- | --- |
| Founding sponsors | `[TO BE FILLED]` | |
| Organisation sponsors | `[TO BE FILLED]` | |
| Individual supporters | `[TO BE FILLED]` | |

- **Sponsor:** `[GitHub Sponsors / Open Collective link: TO BE FILLED]`
- Sponsors never control the technical direction, security policy or licence.

## 10. Links and social channels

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

## 11. Support and contact

| Need | Where |
| --- | --- |
| Bug or feature request | GitHub Issues on the main repository |
| Questions and discussion | GitHub Discussions, or the community chat `[TO BE FILLED]` |
| **Security vulnerability** | **Private** report only. Never a public issue. See [`SECURITY.md`](./SECURITY.md). Acknowledgement target: 3 business days. |
| General contact | `[TO BE FILLED: e.g. hello@shacore.dev]` |
| Security contact | `[TO BE FILLED: e.g. security@shacore.dev]` |
| Sponsorship and partnerships | `[TO BE FILLED: e.g. partners@shacore.dev]` |

Community support is best-effort.

## 12. Security

- Private-by-default routes that fail closed at start-up.
- Default body limits, timeouts, security headers, panic containment and error
  redaction without extra handler code.
- Argon2id password hashing, HS256 JWT (`alg:none` rejected), opt-in CSRF protection,
  SSRF-safe `ServiceClient`, and redacted `Secret` handling.
- `cargo audit` and `cargo deny` configured in CI.
- **No third-party security audit has been performed yet.** The test suite is evidence,
  not certification.

Full threat model: [`SECURITY.md`](./SECURITY.md).

## 13. License and trademarks

Code is dual-licensed under **MIT** or **Apache-2.0**, at your option
([`LICENSE-MIT`](./LICENSE-MIT), [`LICENSE-APACHE`](./LICENSE-APACHE)).
The names "shacore" and "shacore.dev" identify the official project.

## 14. Documentation map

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

## 15. FAQ

**What is shacore today?**
A Rust-native backend API framework (`shacore`, `shacore-core`, `shacore-macro`,
`shacore-api`, `shacore-cli`) plus workspace infrastructure primitives (`shacore-storage`,
`shacore-sqldb`, `shacore-cache`, `shacore-cron`, `shacore-pubsub`).

**Is it production-ready?**
It is pre-release (0.1.0). Read [`PRODUCTION.md`](./PRODUCTION.md) for what has and has
not been verified.

**How does it compare to Encore?**
It is inspired by Encore's infrastructure-from-code ergonomics, implemented in Rust
using compile-time proc-macros (`inventory` + Axum) instead of external static analysis,
dual-licensed MIT/Apache-2.0, with no required control plane or background daemon.

**Will the core stay open source?**
Yes — MIT or Apache-2.0.

**Do you collect CLI or runtime telemetry?**
No. There is no CLI usage reporting or phone-home telemetry.
