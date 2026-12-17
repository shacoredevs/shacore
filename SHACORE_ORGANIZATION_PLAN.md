# shacore.dev: Sample Organization Plan (MVP Focus)

> **This is a sample / planning template.** Names, headcounts, salaries, dates and legal
> structures are **illustrative proposals** to be adapted by the founders. Nothing here
> describes an existing company or committee. Items marked `[TO BE FILLED]` need
> information only the founders have. Legal and tax questions need qualified
> professional advice in your jurisdiction.
>
> Companion documents: [`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md),
> [`SHACORE_BUSINESS_PLAN.md`](./SHACORE_BUSINESS_PLAN.md).

---

## Contents

1. [Purpose and principles](#1-purpose-and-principles)
2. [Legal and ownership structure](#2-legal-and-ownership-structure)
3. [Governance](#3-governance)
4. [Roles and contributor ladder](#4-roles-and-contributor-ladder)
5. [Organisation structure](#5-organisation-structure)
6. [Hiring plan](#6-hiring-plan)
7. [Decision-making](#7-decision-making)
8. [Engineering practices](#8-engineering-practices)
9. [Security and incident response](#9-security-and-incident-response)
10. [Community programme](#10-community-programme)
11. [Code of conduct and community health](#11-code-of-conduct-and-community-health)
12. [Finance and sponsor policy](#12-finance-and-sponsor-policy)
13. [Communication](#13-communication)
14. [Policies and documents to create](#14-policies-and-documents-to-create)
15. [First 90 days](#15-first-90-days)

---

## 1. Purpose and principles

The organisation exists to **steward the shacore open-source framework and sustain it
financially**, while delivering support and services around it.

Principles:

1. **The project outlives any single maintainer or company.** Code and trademarks are
   governed so the open-source framework stays open.
2. **Open by default.** Design discussions and decisions are public unless there is a
   security or legal reason.
3. **Merit and care.** Influence is earned through contributions and stewardship.
4. **Small, senior-biased, remote-first.** High trust, written communication.
5. **Honest status reporting.** Say clearly what is verified and what is not.

## 2. Legal and ownership structure

| Option | Pros | Cons |
| --- | --- | --- |
| **A. Single for-profit company** | Simple, fast | Community relicensing concerns |
| **B. Non-profit foundation / fiscal host** | High community trust; grants | Limited commercial tooling |
| **C. Hybrid (recommended)**: non-profit or fiscal host stewards trademarks/IP; company provides commercial support and services | Trust plus sustainable revenue | Two entities to coordinate |

- **Early stage shortcut:** start with **fiscal hosting** (e.g., Open Source Collective)
  to accept sponsorships before incorporating separate entities.
- **Jurisdiction and entity types:** `[TO BE FILLED]`

### The open-source pledge (to be published)

1. Published versions under MIT OR Apache-2.0 will never be relicensed restrictively.
2. The core backend framework (`shacore`, `-core`, `-macro`, `-api`, `-cli`) stays open
   source.
3. Security fixes land in the open repository first.

## 3. Governance

| Body | Composition | Responsibility |
| --- | --- | --- |
| **Founders / Steering Committee (SC)** | 3 to 5 members, initially founders | Strategy, trademark, budget approval, final escalation |
| **Maintainers' Council** | Active maintainers | Technical direction, releases, RFC decisions, maintainer nominations |
| **Area Working Groups** | Open to contributors | Framework & Macros, CLI & DX, Infrastructure Primitives (`storage`/`sqldb`/`cache`/`cron`/`pubsub`), Docs & Examples, Security |
| **Security Response Team** | 2 to 4 trusted maintainers | Private vulnerability handling and advisories |

- **Sponsors never control** releases, technical decisions or licensing.

## 4. Roles and contributor ladder

| Level | How you get there | Rights and duties |
| --- | --- | --- |
| **User** | Use the framework | Report issues, ask questions |
| **Contributor** | First merged change (code, docs, tests, examples) | Credited in contributor list |
| **Reviewer** | Sustained quality contributions in an area | Review and approve changes in that area |
| **Maintainer** | Nominated by maintainers; consensus after 7-day window | Merge rights, release participation |
| **Steering member** | Founder seat or election | Strategic oversight, budget, trademark |
| **Emeritus** | Stepped back or inactive for 12 months | Honoured, no active merge rights |

## 5. Organisation structure (early stage to ~8 people)

```mermaid
flowchart TD
    LEAD["Founders / Core Maintainers"]
    LEAD --> ENG["Framework & CLI Engineering<br/>(shacore, -core, -macro, -api, -cli)"]
    LEAD --> INFRA["Infrastructure & Ops<br/>(storage, sqldb, cache, cron, pubsub, CI, k8s)"]
    LEAD --> SEC["Security & Audits"]
    LEAD --> DX["Docs, Examples & Community Support"]
```

## 6. Hiring plan

> Headcount is staged strictly by revenue or committed funding.

| Stage | Trigger | Roles added | Total FTE |
| --- | --- | --- | ---: |
| 0. Founding | Today | Founder(s), part-time | 1 to 3 |
| 1. Foundation | Sponsorship or first contracts | Senior Rust engineer (Framework/API), Security-minded engineer | 3 to 4 |
| 2. Support & DX | Recurring support customers | Developer advocate / technical writer, Solutions & support engineer | 5 to 6 |
| 3. Growth | Sustainable recurring revenue | Infrastructure/SRE engineer, Operations lead | 7 to 8 |

## 7. Decision-making

| Decision type | Who decides | Process |
| --- | --- | --- |
| Bug fixes, doc updates | Reviewer / maintainer | Pull request and review |
| Breaking changes or new public APIs | Maintainers' Council | RFC in repository, 7-day public comment, lazy consensus |
| Releases | Maintainers' Council | Lockstep publish checklist |
| Security incidents | Security Response Team | Private; see section 9 |

## 8. Engineering practices

- **Branching:** trunk-based on `main`; required `CI success` status check.
- **Review:** one approving reviewer; two for security-sensitive code (auth, JWT,
  passwords, CSRF, rate limiting, credential handling, macro guards).
- **Quality gate:** `cargo fmt`, `cargo clippy -- -D warnings`, `cargo hack` feature
  matrix, `cargo test`, `cargo doc --no-deps`, `cargo audit`, `cargo deny`.
- **Tests as evidence:** every documented guarantee points to an automated test.
- **Release order:** lockstep versioning across `shacore-core`, `shacore-macro`,
  `shacore-api`, `shacore`, `shacore-cli`.

## 9. Security and incident response

| Item | Policy |
| --- | --- |
| Reporting | Private only (see [`SECURITY.md`](./SECURITY.md)); never public issues |
| Acknowledgement | Within 3 business days |
| Advisories | GitHub Security Advisories plus RustSec entry when applicable |
| Dependency checks | `cargo audit` and `cargo deny` in CI; Dependabot enabled |
| External audit | Commission an independent review before 1.0 |

## 10. Community programme

- Beginner-friendly onboarding via [`GETTING_STARTED.md`](./GETTING_STARTED.md) and the
  three tier examples (`examples/tier1-*`, `tier2-*`, `tier3-*`).
- "Good first issue" labels and release-note contributor credits.
- Channels: GitHub Discussions plus a community chat `[TO BE FILLED]`.

## 11. Code of conduct and community health

- Adopt Contributor Covenant as `CODE_OF_CONDUCT.md`.
- Enforce confidentially with clear escalation (private reminder, warning, temporary
  suspension, ban).

## 12. Finance and sponsor policy

- Spending priorities: (1) maintainer time, (2) security audits, (3) CI infrastructure,
  (4) community programmes.
- Sponsors receive recognition and support priority where applicable, never governance
  votes or control over releases.

## 13. Communication

- **Design and decisions:** GitHub Issues, RFCs and Discussions (public, written).
- **Security:** private reports only.
- **Releases:** honest release notes matching [`PRODUCTION.md`](./PRODUCTION.md).

## 14. Policies and documents to create

| Document | Purpose | Priority |
| --- | --- | --- |
| `CONTRIBUTING.md` | How to contribute; DCO sign-off | High |
| `CODE_OF_CONDUCT.md` | Community standards | High |
| `GOVERNANCE.md` | Maintainer and RFC process | High |
| `CHANGELOG.md` | Release history | High |
| `RELEASING.md` | Ordered crates.io release steps | Medium |
| Open-source pledge & trademark policy | Licensing and brand clarity | Medium |

## 15. First 90 days

**Days 1 to 30: Verify and organise**
- Fill `[TO BE FILLED]` fields in `ABOUT_SHACOREDEV.md`.
- Add `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `GOVERNANCE.md`.
- Protect `main` with required `CI success` check; enable Dependabot and private
  vulnerability reporting.
- Run GitHub Actions CI for the first time and fix any issues (including `cargo-deny`).

**Days 31 to 60: Verify infrastructure and publish MVP**
- Verify the `Dockerfile`, `docker-compose.yml` and `k8s/` overlays on real targets.
- Exercise `shacore-storage` against real S3/GCS/Azure staging buckets.
- Publish the five MVP crates (`shacore-core`, `shacore-macro`, `shacore-api`,
  `shacore`, `shacore-cli`) to crates.io in dependency order.

**Days 61 to 90: Community and early adopters**
- Verify `cargo install shacore-cli` and `shacore app create` from a clean machine, then
  update `GETTING_STARTED.md` and example manifests from path/git to crates.io versions.
- Recruit 3 to 5 early design-partner teams using the framework.
- Scope the first independent security review.
