# shacore.dev: Sample Business Plan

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
3. [Product and roadmap](#3-product-and-roadmap)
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

**shacore.dev** builds an open-source, Rust-native platform that starts as a secure
backend framework and grows into a foundation for **AI agents, cloud engineering and
operations, embedded/IoT and robotics, game servers and quantum-classical computing**.

**The core is free and stays free** (MIT OR Apache-2.0). The business earns revenue from
what teams will pay for *around* it:

1. **shacore Cloud**: managed deployment and operations, derived from the code
   (`shacore deploy`, provisioning, secrets, observability).
2. **Support and services**: subscriptions, training, architecture reviews, migrations.
3. **Enterprise add-ons**: SSO and audit tooling, compliance packs, fleet and device
   management, agent governance.
4. **Sponsorship and grants** to fund the open core.

**Where we stand.** The backend framework, CLI and infrastructure primitives exist and are
tested; the AI, cloud, IoT, game, networking and quantum crates are scaffolds. Containers,
Kubernetes assets and CI have been written but not yet exercised on real infrastructure.
Nothing has been published to crates.io. The plan below is staged to respect that.

## 2. Problem and opportunity

| Pain | Who feels it |
| --- | --- |
| Infrastructure config drifts from the code that needs it; teams hand-write YAML. | Backend and platform engineers |
| Secure defaults are optional in most frameworks; one forgotten check is an incident. | Security teams, regulated industries |
| AI agents need typed, permissioned, auditable interfaces to systems, and most APIs are not designed for that. | Teams adopting agents |
| Each domain (cloud, device, game, simulation) uses a different toolchain and security model. | Companies shipping across the stack |
| Rust is increasingly chosen for safety and performance but has less "batteries-included" backend tooling than other ecosystems. | Rust adopters |

**Opportunity:** be the integrated, trustworthy, Rust-native option, with an honest,
evidence-backed security story, in the period where agentic software and cloud automation
are both growing quickly.

## 3. Product and roadmap

### 3.1 Product pillars

| Pillar | Description | State |
| --- | --- | --- |
| **shacore Framework** | API engine, macros, OpenAPI, auth, infra primitives, CLI | Working (pre-release) |
| **shacore Cloud** | Manifest generation, `shacore deploy`, secrets, telemetry, environments | Scaffold |
| **shacore Agents** | Agent tool runtime: permissioned tools, audit, approval hooks, MCP | Scaffold |
| **shacore Edge** | `no_std` embedded/IoT primitives, device-to-cloud protocol, OTA patterns | Scaffold |
| **shacore Realtime** | QUIC/gRPC networking, game server and state replication | Scaffold |
| **shacore Quantum** | Quantum-classical hybrid optimisation engine | Scaffold |

### 3.2 Phasing

| Phase | Focus | Commercial relevance |
| --- | --- | --- |
| 1. Foundation | Publish core crates, verify CI/Docker/k8s/cloud-storage, real readiness checks | Credibility and adoption; no revenue |
| 2. Platform | Facade re-exports, SDK languages, distributed limits, asymmetric JWT, manifest generator | Design partners; first paid support |
| 3. Agents and Cloud | Agent runtime, `shacore deploy`, managed hosting beta | First recurring revenue (Cloud, Enterprise) |
| 4. Beyond the server | Edge, Realtime, Quantum crates | New verticals; partner and licensing revenue |

Each domain is released only when documented, tested and independently publishable.

## 4. Market and customers

> Market sizes are deliberately not quoted here; cite a current, sourced analyst report
> before using any. `[TO BE FILLED: sourced figures]`

### Target segments (in priority order)

| # | Segment | Why they buy | Entry product |
| --- | --- | --- | --- |
| 1 | **Rust-first startups and scale-ups** building APIs | Speed to a secure, documented service | Framework (free) then support |
| 2 | **Platform / DevOps teams** tired of YAML drift | Code-derived deployments | Cloud |
| 3 | **AI-product teams** exposing systems to agents | Governed, typed tool interfaces | Agents (+ Enterprise) |
| 4 | **IoT, robotics and embedded teams** with cloud back ends | One toolchain from device to cloud | Edge |
| 5 | **Game studios and simulation teams** | Safe, fast authoritative servers | Realtime |
| 6 | **Research and optimisation teams** | Hybrid quantum-classical workflows | Quantum |

### Personas

- **Priya, backend engineer.** Wants endpoints that are secure by default and an SDK she
  doesn't hand-write.
- **Marcus, platform lead.** Wants deployments generated from source and an audit trail.
- **Aiko, AI product lead.** Needs agents to call internal systems with least privilege
  and full logs.
- **Tomás, embedded engineer.** Wants shared types between firmware and the cloud service.

## 5. Competitive landscape

| Alternative | Strength | shacore's angle |
| --- | --- | --- |
| Encore (TypeScript/Go) | Mature infrastructure-from-code and cloud | Rust-native, compile-time macros, permissive licence, no required control plane |
| Axum / Actix / Rocket | Excellent HTTP building blocks | Higher-level: secure defaults, OpenAPI/SDKs, infra primitives, CLI |
| Spring / NestJS / Rails | Huge ecosystems | Memory safety, performance, small footprint |
| Terraform / Pulumi / Crossplane | Infra provisioning | Derive infra from application code |
| Agent frameworks (Python/TS) | Fast prototyping of agents | Typed, governed tool surfaces on a safe runtime |

**Honest positioning:** shacore is early and will not out-feature mature ecosystems soon.
The wedge is *secure-by-default, evidence-backed, Rust-native, and one kernel across
domains*.

## 6. Business model

### 6.1 Open-core principles

- The framework and all libraries needed to build and self-host remain MIT/Apache-2.0.
- Paid products add *operations, governance and support*, never remove open features.
- Anything that is a security fix goes to the open core first.

### 6.2 Revenue streams (illustrative pricing)

| Stream | Offering | Illustrative price |
| --- | --- | --- |
| **Community** | Framework, CLI, docs, community support | Free |
| **Support: Standard** | Business-hours support, security advisories, upgrade guidance | \$500 to \$2,000 per month |
| **Support: Enterprise** | 24/7, named engineer, SLA, architecture reviews | \$5,000 to \$25,000 per month |
| **Cloud: Developer** | Managed deploy, 1 environment, shared infra | Free tier, then usage-based |
| **Cloud: Team** | Multiple environments, secrets, observability, previews | About \$25 per seat per month plus usage |
| **Cloud: Enterprise** | SSO/SAML, audit logs, private networking, dedicated clusters | Custom (annual contract) |
| **Agent Governance add-on** | Policy engine, approval workflows, audit export | Per-agent or per-seat; custom |
| **Services** | Training, migration, design reviews, custom integrations | \$1,500 to \$2,500 per day |
| **Sponsorship / grants** | GitHub Sponsors, foundation and corporate grants | Variable |
| **Marketplace (later)** | Certified plugins and templates, revenue share | 15% to 30% share |

### 6.3 Unit economics to validate

- Average Team account: 8 seats, about \$200 per month plus about \$150 usage.
- Gross margin target on Cloud: 65% to 75% at scale (hosting is the main cost).
- Support attach rate among Cloud Enterprise accounts: target above 50%.

## 7. Go-to-market

1. **Earn trust in public.** Keep the "verified / not verified" documents current;
   publish a first third-party security review; publish reproducible benchmarks.
2. **Teach.** Tutorials, the three tier examples, conference talks, a regular blog.
3. **Land through developers.** `cargo install shacore-cli`, a 10-minute guide, templates.
4. **Design partners.** 5 to 10 teams in segments 1 to 3 get direct engineering access in
   return for feedback and case studies.
5. **Ecosystem.** Integrations with Kubernetes, major clouds, Postgres/Redis providers,
   observability stacks and agent protocols (MCP).
6. **Community.** Discussions, chat, office hours, contributor programme, sponsor
   recognition.
7. **Channel partners (later).** Consultancies and cloud marketplaces.

**Funnel:** discover, try, ship a service, adopt in production, buy support or Cloud,
expand to other domains.

## 8. Operations and delivery

- **Engineering:** monorepo, lockstep versions, CI gates (fmt, check, feature matrix,
  clippy, tests, doc, audit, deny), release by tag.
- **Infrastructure:** GitHub Actions, container registry, docs hosting, status page for
  Cloud.
- **Support process:** triage SLA, severity levels, public advisory process.
- **Security operations:** private disclosure, 3-business-day acknowledgement, patch and
  advisory workflow, dependency monitoring.
- **Compliance roadmap (Cloud):** SOC 2 Type I then II once there are paying customers.

## 9. Financial plan (illustrative)

> All numbers below are placeholder assumptions to demonstrate structure. Do not quote
> them externally.

### 9.1 Three-year scenario (USD)

| | Year 1 | Year 2 | Year 3 |
| --- | ---: | ---: | ---: |
| **Revenue** | | | |
| Support subscriptions | 60,000 | 300,000 | 900,000 |
| Cloud | 0 | 120,000 | 1,000,000 |
| Services and training | 80,000 | 200,000 | 350,000 |
| Sponsorship and grants | 60,000 | 120,000 | 200,000 |
| **Total revenue** | **200,000** | **740,000** | **2,450,000** |
| **Costs** | | | |
| People (see org plan) | 420,000 | 900,000 | 1,700,000 |
| Infrastructure and tools | 30,000 | 120,000 | 400,000 |
| Security audits and legal | 40,000 | 60,000 | 100,000 |
| Marketing and community | 30,000 | 70,000 | 150,000 |
| General and admin | 20,000 | 50,000 | 100,000 |
| **Total costs** | **540,000** | **1,200,000** | **2,450,000** |
| **Net** | **(340,000)** | **(460,000)** | **0** |

The model reaches break-even around the end of year 3 *if* Cloud launches in year 2 and
reaches roughly 150 paying teams. Cumulative funding need through year 3 is therefore
about **\$800,000**, plus a safety margin.

### 9.2 Key drivers

| Driver | Assumption |
| --- | --- |
| Time to first paid support customer | Within 6 months of the first crates.io release |
| Enterprise support customers | 3 (Y1), 10 (Y2), 25 (Y3) |
| Paying Cloud teams | 0 (Y1), 40 (Y2), 150 (Y3) |
| Revenue churn | Below 10% annually |
| Hiring | Staged by cash, never ahead of it |

### 9.3 Sensitivity

- Cloud launch slips one year: Year 3 revenue falls by roughly 40%; funding need rises
  by about \$400,000.
- Support converts at half the assumed rate: funding need rises by about \$250,000.
- Grants or sponsorship double: need falls by about \$300,000.

## 10. Funding and use of funds

### Sources, in order of preference

1. **Revenue** from support and services (lowest dilution, validates demand).
2. **Sponsorship and grants** (GitHub Sponsors, Sovereign Tech-style funds,
   foundation and cloud-provider open-source programmes). `[TO BE FILLED: shortlist]`
3. **Pre-seed / seed investment**, only if mission and licence commitments are protected
   in writing (see organisation plan: governance).
4. **Strategic partners** (cloud providers, hardware vendors) via co-marketing or
   credits, not control.

### Use of a hypothetical \$800,000 raise

| Use | Share |
| --- | ---: |
| Engineering (core, cloud, agents) | 55% |
| Security audit and compliance | 10% |
| Infrastructure and tooling | 10% |
| Developer relations and docs | 15% |
| Legal, finance, admin | 5% |
| Reserve | 5% |

## 11. Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| **Scope sprawl**: too many domains, none excellent | High | High | Ship one domain at a time; scaffolds stay labelled; facade only exposes finished crates |
| Unverified infrastructure paths fail in the real world | Medium | High | Phase 1 verifies CI, Docker, k8s, cloud storage before any marketing claim |
| Security incident damages trust | Medium | Very high | Defaults-first design, mutation-checked tests, external audit, disclosure process |
| Larger vendors copy the approach | Medium | Medium | Move on trust, openness and the multi-domain kernel; community ownership |
| Rust talent scarcity | Medium | Medium | Remote-first hiring, contributor pipeline, mentorship |
| Slow adoption (framework fatigue) | Medium | High | Great docs, migration paths, design partners, visible production references |
| Open-core backlash | Low | High | Publish the open-core pledge; never relicense existing code |
| Maintainer burnout / bus factor | Medium | High | Multiple maintainers, governance, paid maintainer time |
| Dependency or supply-chain compromise | Low | Very high | `cargo audit`/`deny`, pinned lockfile, review of new dependencies |
| Regulatory exposure (data, AI) | Medium | Medium | Privacy-by-design, no default telemetry, legal review before hosted offerings |
| Domain bets (quantum, robotics) arrive late | Medium | Low | Keep them as low-cost, community-driven tracks until demand exists |

## 12. Milestones and metrics

| Horizon | Milestone | Success measure |
| --- | --- | --- |
| 0 to 3 months | Core crates verified and published; docs fixed; first security review scoped | crates.io release; CI green on GitHub; Docker build verified |
| 3 to 6 months | 5 design partners; first paid support; public roadmap | 5 partners, 1 paying customer |
| 6 to 12 months | Manifest generator; agent runtime alpha; contributor programme | 25 external contributors; 3 support customers |
| 12 to 24 months | Cloud beta; SOC 2 Type I started; second SDK language | 40 paying Cloud teams |
| 24 to 36 months | Cloud GA; Edge and Realtime crates published | Break-even path; 150 Cloud teams |

**Ongoing metrics:** GitHub stars (vanity, tracked lightly), monthly active developers
(opt-in signals only), time-to-first-endpoint, issues closed per month, mean time to
security-advisory, external contributors, support NPS, monthly recurring revenue, gross
margin, churn.

## 13. Legal, licensing and compliance

- **Licence:** MIT OR Apache-2.0 for the open core. Commit publicly not to relicense
  published versions.
- **Contributor terms:** adopt DCO sign-off (preferred) or a lightweight CLA.
- **Entity:** choose between a company, a non-profit foundation, or a hybrid
  (foundation owns the IP, company sells services). See the organisation plan.
- **Trademarks:** register and publish a trademark policy for "shacore" and "shacore.dev".
- **Privacy:** no telemetry by default; any future telemetry is opt-in and documented.
- **Export and AI regulation:** review cryptography export rules and applicable AI
  regulation before shipping hosted agent features.
- **Open-source compliance:** `cargo deny` licence policy stays enforced; SBOM published
  with releases.

## 14. Assumptions to validate

1. Teams will pay for managed deployment derived from Rust source.
2. Agent governance is a purchasable need, not just a feature.
3. A multi-domain kernel is a benefit and not a distraction for buyers.
4. A permissive licence plus services can fund the core at the assumed scale.
5. The unverified infrastructure paths work (Docker, Kubernetes, cloud storage, CI).
6. Competitive moves by incumbents do not close the gap before Phase 3.

Review these quarterly and update the plan accordingly.
