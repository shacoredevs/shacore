# shacore.dev: Sample Business Plan (MVP Focus)

> **This is a sample / planning template.** Every figure, price, headcount and date in
> this document is an **illustrative assumption** for discussion, not a forecast, a
> commitment or a statement of fact. No revenue, customers or funding exist today.
> Replace the assumptions with your own before relying on any number. Items marked
> `[TO BE FILLED]` need information only the founders have.
>
> Companion documents: [`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md),
> [`SHACORE_ORGANIZATION_PLAN.md`](./SHACORE_ORGANIZATION_PLAN.md).

---

## Contents

1. [Executive summary](#1-executive-summary)
2. [Problem and opportunity](#2-problem-and-opportunity)
3. [Product scope (MVP)](#3-product-scope-mvp)
4. [Market and customers](#4-market-and-customers)
5. [Competitive landscape](#5-competitive-landscape)
6. [Business model](#6-business-model)
7. [Go-to-market](#7-go-to-market)
8. [Operations and delivery](#8-operations-and-delivery)
9. [Financial plan (illustrative)](#9-financial-plan-illustrative)
10. [Funding and use of funds](#10-funding-and-use-of-funds)
11. [Risks and mitigations](#11-risks-and-mitigations)
12. [Milestones and metrics](#12-milestones-and-metrics)
13. [Legal, licensing and compliance](#13-legal-licensing-and-compliance)
14. [Assumptions to validate](#14-assumptions-to-validate)

---

## 1. Executive summary

**shacore.dev** builds an open-source, Rust-native backend framework focused on **secure
by default APIs, compile-time contract extraction, and zero-ceremony developer
tooling**.

**The open framework is free and stays free** (MIT OR Apache-2.0). A commercial
sustainability model around the MVP can focus on services teams pay for around it:

1. **Support subscriptions**: security advisories, upgrade guidance, SLAs, architecture
   reviews for teams running `shacore` in production.
2. **Professional services and training**: onboarding, migrations to Rust/shacore,
   custom integrations, security hardening reviews.
3. **Managed deployment and enterprise tooling (optional later add-on)**: hosted
   operations, SSO/audit tooling, and compliance support built around standard Docker and
   Kubernetes deployments.
4. **Sponsorship and grants** to fund maintainer time and security audits.

**Where we stand.** The MVP framework crates (`shacore-core`, `shacore-macro`,
`shacore-api`, `shacore`, `shacore-cli`) and the five workspace infrastructure primitives
(`shacore-storage`, `shacore-sqldb`, `shacore-cache`, `shacore-cron`, `shacore-pubsub`)
are implemented and locally tested. Container builds, Kubernetes manifests, CI workflows
on GitHub and real cloud storage integrations still need live verification, and nothing
has been published to crates.io yet.

## 2. Problem and opportunity

| Pain | Who feels it |
| --- | --- |
| Teams hand-wire boilerplate across web routers, auth, validation, rate limiting, metrics and OpenAPI specs. | Rust backend engineers |
| Security defaults are opt-in in many frameworks; one missed guard or leaked 5xx detail creates an incident. | Security-conscious engineering teams |
| API specs and client SDKs drift from server handlers. | Full-stack and API teams |
| Multi-service Rust workspaces lack opinionated structure validation and local runner ergonomics. | Platform and startup teams |

**Opportunity:** offer a cohesive, batteries-included, secure-by-default Rust backend
framework with an honest, test-backed security posture.

## 3. Product scope (MVP)

| Offering | Description | State |
| --- | --- | --- |
| **shacore Framework** (`shacore`, `-core`, `-macro`, `-api`) | Axum/Hyper HTTP engine, proc-macro route/auth/service registration, private-by-default guards, JWT/Argon2id/CSRF, rate limits, metrics, OpenAPI 3, `ServiceClient` | Working (pre-release 0.1.0) |
| **shacore CLI** (`shacore-cli`) | `app create`, `dev`, `run`, `build`, `sdk` (TypeScript), `check` | Working (pre-release 0.1.0) |
| **Infrastructure primitives** (`shacore-storage`, `-sqldb`, `-cache`, `-cron`, `-pubsub`) | Object storage, Postgres, Redis/memory cache, scheduled jobs, typed pub/sub | Working (`publish = false`) |
| **Deployment templates** | Multi-stage `Dockerfile`, `docker-compose.yml`, Kustomize `k8s/` overlays, GitHub workflows | Written, awaiting live verification |

### Near-term MVP priorities

1. Verify GitHub Actions CI (`fmt`, `check`, `feature-matrix`, `clippy`, `test`, `doc`,
   `audit`, `deny`), Docker builds, Kubernetes overlays, and real cloud object storage.
2. Publish the five MVP crates to crates.io in dependency order (`shacore-core`,
   `shacore-macro`, `shacore-api`, `shacore`, `shacore-cli`).
3. Harden readiness checks (`/readyz`) and gather feedback from early adopters.

## 4. Market and customers

> Market sizes are deliberately not quoted here; cite a current, sourced analyst report
> before using any. `[TO BE FILLED: sourced figures]`

### Target segments (in priority order)

| # | Segment | Why they adopt | Entry product |
| --- | --- | --- | --- |
| 1 | **Rust-first startups and scale-ups** building web APIs | Speed to a secure, documented service with minimal dependencies | Framework + CLI (free), then support |
| 2 | **Backend teams migrating performance- or safety-critical APIs to Rust** | Predictable performance, private-by-default auth, OpenAPI/TS client generation | Training, services, support |
| 3 | **Regulated or security-focused engineering orgs** | Test-verified security headers, panic containment, error redaction, `cargo audit`/`deny` | Enterprise support, audits |

### Personas

- **Priya, backend engineer.** Wants endpoints that are secure by default and an SDK she
  does not hand-write.
- **Marcus, platform lead.** Wants standard containers, Kubernetes manifests, Prometheus
  metrics and structured JSON logs without bespoke glue.

## 5. Competitive landscape

| Alternative | Strength | shacore's angle |
| --- | --- | --- |
| Encore (TypeScript/Go) | Mature infrastructure-from-code workflow | Rust-native, compile-time proc-macros, MIT/Apache-2.0, no required control plane or daemon |
| Axum / Actix / Rocket | Flexible, mature HTTP building blocks | Higher-level batteries: private-by-default routing, OpenAPI + TS SDK, production hardening out of the box |
| Spring / NestJS / Rails | Large ecosystems | Rust memory safety, low footprint, compile-time checks |

**Honest positioning:** shacore is early (0.1.0) and deliberately focuses on doing one
thing well — a secure, cohesive Rust backend API framework.

## 6. Business model

### 6.1 Open-core principles

- The framework, CLI and libraries needed to build and self-host remain MIT/Apache-2.0.
- Paid offerings cover **support, services and operational tooling**, never removing
  open-source security or framework features.
- Security fixes always land in the open repository first.

### 6.2 Revenue streams (illustrative pricing)

| Stream | Offering | Illustrative price |
| --- | --- | --- |
| **Community** | Open-source crates, CLI, docs, community support | Free |
| **Support: Standard** | Business-hours support, security advisories, upgrade help | \$500 to \$2,000 per month |
| **Support: Enterprise** | 24/7 SLA, named engineer, architecture & security reviews | \$5,000 to \$25,000 per month |
| **Services & training** | Team onboarding, API migrations, custom examples/templates | \$1,500 to \$2,500 per day |
| **Hosted / Team ops (optional later)** | Managed observability, previews, or enterprise compliance packs | Custom / per-seat |
| **Sponsorship / grants** | GitHub Sponsors, foundation and ecosystem grants | Variable |

### 6.3 Unit economics to validate

- Support attach rate and willingness to pay for Rust API migrations and security reviews.
- Cost of third-party security audits relative to early sponsorship and services income.

## 7. Go-to-market

1. **Publish and verify.** Ship the 0.1.0 crates to crates.io and verify CI, Docker and
   Kubernetes paths openly.
2. **Earn trust with evidence.** Keep [`PRODUCTION.md`](./PRODUCTION.md) and
   [`SECURITY.md`](./SECURITY.md) honest; commission a third-party security review when
   funded.
3. **Developer onboarding.** `cargo install shacore-cli`, [`GETTING_STARTED.md`](./GETTING_STARTED.md),
   and the Tier 1–3 example applications.
4. **Design partners.** Work closely with 3 to 5 early teams building real APIs with
   `shacore` in exchange for feedback and case studies.

## 8. Operations and delivery

- **Engineering:** Cargo workspace, lockstep crate versions, GitHub Actions CI (`fmt`,
  `check`, `feature-matrix`, `clippy`, `test`, `doc`, `audit`, `deny`), tag-driven CLI
  binary releases.
- **Security operations:** private disclosure (`SECURITY.md`), 3-business-day
  acknowledgement target, `cargo audit` and `cargo deny` gates.

## 9. Financial plan (illustrative)

> All numbers below are placeholder assumptions to demonstrate structure. Do not quote
> them externally.

### 9.1 Three-year scenario (USD)

| | Year 1 | Year 2 | Year 3 |
| --- | ---: | ---: | ---: |
| **Revenue** | | | |
| Support subscriptions | 60,000 | 240,000 | 600,000 |
| Services and training | 80,000 | 200,000 | 350,000 |
| Sponsorship and grants | 60,000 | 120,000 | 180,000 |
| **Total revenue** | **200,000** | **560,000** | **1,130,000** |
| **Costs** | | | |
| People (see org plan) | 300,000 | 550,000 | 950,000 |
| Infrastructure and tools | 20,000 | 40,000 | 70,000 |
| Security audits and legal | 40,000 | 60,000 | 80,000 |
| Marketing and community | 20,000 | 50,000 | 80,000 |
| General and admin | 20,000 | 40,000 | 60,000 |
| **Total costs** | **400,000** | **740,000** | **1,240,000** |
| **Net** | **(200,000)** | **(180,000)** | **(110,000)** |

### 9.2 Key drivers

| Driver | Assumption |
| --- | --- |
| Time to first paid support / services engagement | Within 6 months of the 0.1.0 crates.io release |
| Support customers | 3 (Y1), 10 (Y2), 20 (Y3) |
| Hiring | Staged strictly by cash and revenue |

## 10. Funding and use of funds

1. **Services and support revenue** (lowest dilution, proves demand).
2. **Sponsorship and open-source grants** `[TO BE FILLED: shortlist]`.
3. **Pre-seed investment** only if mission and MIT/Apache-2.0 commitments remain intact.

## 11. Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Unverified Docker/k8s/cloud paths fail in real environments | Medium | High | Verify CI, containers, k8s overlays and real cloud storage before 1.0 |
| Security incident damages trust | Medium | Very high | Defaults-first design, mutation-checked tests, external audit, disclosure process |
| Framework fatigue / slow Rust web adoption | Medium | High | Clear docs, beginner-friendly tier examples, low boilerplate |
| Maintainer burnout / bus factor | Medium | High | Multiple maintainers, clear governance, funded maintainer time |
| Dependency or supply-chain compromise | Low | Very high | `cargo audit`/`deny`, pinned lockfile, minimal dependencies |

## 12. Milestones and metrics

| Horizon | Milestone | Success measure |
| --- | --- | --- |
| 0 to 3 months | CI green on GitHub; Docker/k8s verified; 5 MVP crates published to crates.io | Clean `cargo install shacore-cli` and `shacore app create` workflow |
| 3 to 6 months | First 3–5 design partners; `/readyz` dependency checks; infrastructure crates published | 5 teams running `shacore` in staging/prod; 1 paid engagement |
| 6 to 12 months | First third-party security review; additional SDK/auth capabilities as demanded by users | Audit published; 3+ recurring support customers |

## 13. Legal, licensing and compliance

- **Licence:** MIT OR Apache-2.0.
- **Contributor terms:** DCO sign-off (preferred) or lightweight CLA.
- **Trademarks:** clear policy for "shacore" and "shacore.dev".
- **Privacy:** no default telemetry in the CLI or framework.
- **Supply chain:** `cargo deny` licence/advisory rules enforced in CI.

## 14. Assumptions to validate

1. Rust teams value an opinionated, batteries-included framework over assembling Axum crates manually.
2. Private-by-default routing and generated OpenAPI/TypeScript SDKs drive adoption.
3. Teams running shacore in production will pay for support, reviews and training.
4. Docker, Kubernetes and cloud storage integrations verify cleanly on live environments.
