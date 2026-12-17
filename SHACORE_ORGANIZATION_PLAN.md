# shacore.dev: Sample Organization Plan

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
14. [Culture and ways of working](#14-culture-and-ways-of-working)
15. [Policies and documents to create](#15-policies-and-documents-to-create)
16. [First 90 days](#16-first-90-days)

---

## 1. Purpose and principles

The organisation exists to **steward the shacore open-source project and sustain it
financially**, while building products around it (see the business plan).

Principles:

1. **The project outlives the company.** Code, trademarks and the roadmap are governed so
   that no single person or sponsor can take them away from the community.
2. **Open by default.** Design discussions, roadmap and decisions are public unless there
   is a security or legal reason.
3. **Merit and care.** Influence is earned by contribution and conduct.
4. **Small, senior-biased, remote-first.** Few people, high trust, written communication.
5. **Honest status reporting.** Internally and publicly: say what is verified and what is
   not.

## 2. Legal and ownership structure

Three common options. The recommendation is a **hybrid**.

| Option | Pros | Cons |
| --- | --- | --- |
| **A. Single for-profit company** owns everything | Simple, fast, easy fundraising | Community trust risk; relicensing worries |
| **B. Non-profit foundation** owns everything | Maximum community trust; grants | Slow to commercialise; limited investment |
| **C. Hybrid (recommended)**: foundation owns IP and trademarks; a company builds commercial products under licence and employs most maintainers | Trust plus a sustainable revenue path | Two entities to run; needs clear boundaries |

### Recommended hybrid

```mermaid
flowchart TD
    COM["Community: users, contributors, sponsors"]
    FND["shacore Foundation (non-profit)<br/>owns trademarks, copyright assignments or DCO,<br/>holds the open-source pledge"]
    CO["shacore.dev Inc. (for-profit)<br/>Cloud, support, enterprise add-ons"]
    REPO["Open core repositories<br/>MIT OR Apache-2.0"]

    COM --> FND
    FND -->|"owns / stewards"| REPO
    FND -->|"trademark licence"| CO
    CO -->|"funds maintainers, contributes upstream"| REPO
    COM -->|"contribute under DCO"| REPO
```

- **Jurisdiction and entity types:** `[TO BE FILLED]` (for example a US 501(c)(6) or
  Delaware PBC, a UK CIC, a Dutch Stichting, or fiscal hosting through an existing
  foundation such as Open Source Collective as a starting point).
- **Early stage shortcut:** begin with **fiscal hosting** (a hosted collective) to accept
  sponsorship without forming an entity, then form the company and foundation when
  revenue justifies it.

### The open-source pledge (to be published)

1. Existing released versions will never be relicensed to something more restrictive.
2. The framework needed to build and self-host services stays MIT/Apache-2.0.
3. Security fixes land in the open core first.
4. The trademark policy permits fair, unconfused use by the community.

## 3. Governance

### 3.1 Bodies

| Body | Composition | Responsibility |
| --- | --- | --- |
| **Founders / Steering Committee (SC)** | 3 to 5 members, initially the founders; seats later elected by maintainers | Strategy, roadmap, trademark, budget approval, final escalation |
| **Maintainers' Council** | All active maintainers | Technical direction, releases, RFC decisions, maintainer nominations |
| **Domain Working Groups** | Open to contributors | One per domain: Core/API, Cloud, Agents, Edge/IoT/Robotics, Realtime/Game, Quantum, Docs/DX, Security |
| **Security Response Team** | 2 to 4 trusted maintainers | Vulnerability handling, advisories |
| **Community Team** | Volunteers and staff | Moderation, events, newsletter, onboarding |
| **Advisory Board (optional, later)** | Practitioners and sponsor reps | Non-binding advice, no control over roadmap or licence |

### 3.2 Safeguards

- **Sponsors buy recognition and support, never control** of roadmap, licence or releases.
- No single employer should hold a majority of SC seats once the SC is elected
  (suggested cap: no more than 2 of 5 from one organisation).
- Licence changes and trademark policy changes require a supermajority of the SC **and**
  a public comment period.
- Founders' seats transition to elected seats on a published timeline `[TO BE FILLED]`.

## 4. Roles and contributor ladder

| Level | How you get there | Rights and duties |
| --- | --- | --- |
| **User** | Install it | Report issues, ask questions |
| **Contributor** | First merged change (code, docs, tests, design, triage) | Credited in contributor list |
| **Reviewer** | Sustained good contributions in an area | Can approve changes in that area |
| **Maintainer** | Nominated by maintainers; consensus, no objections for 7 days | Merge rights, release participation, vote in the Maintainers' Council |
| **Domain lead** | Appointed by the council for a working group | Owns the domain roadmap and quality bar |
| **Steering member** | Founder seat or election | Strategic oversight, budget, trademark |
| **Emeritus** | Stepped back voluntarily or after 12 months' inactivity | Honoured, no active rights; can return quickly |

Non-code contributions (documentation, security review, community, translation, design)
count equally toward advancement.

## 5. Organisation structure

### 5.1 Target structure at around 15 people

```mermaid
flowchart TD
    CEO["Founder / CEO"]
    CTO["Founder / CTO"]
    CEO --> OPS["Operations and Finance"]
    CEO --> GTM["Go-to-Market and Community"]
    CTO --> CORE["Core Platform team: API, macros, CLI, infra primitives"]
    CTO --> CLOUD["Cloud and Reliability team"]
    CTO --> AGENT["Agents and AI team"]
    CTO --> SEC["Security engineering"]
    GTM --> DEVREL["Developer Relations and Docs"]
    GTM --> SUPPORT["Support and Solutions"]
    CEO --> LEGAL["Legal and Compliance (external at first)"]
```

### 5.2 Teams

| Team | Mission | Primary outputs |
| --- | --- | --- |
| **Core Platform** | The framework everyone depends on | `shacore-core`, `-macro`, `-api`, `-cli`, infra primitives |
| **Cloud and Reliability** | Code-derived infrastructure and operations | `shacore-cloud`, `shacore deploy`, managed Cloud |
| **Agents and AI** | Governed agent tooling | `shacore-ai`, MCP integration, policy engine |
| **Security engineering** | Make secure the default and prove it | Threat models, audits, mutation tests, advisories |
| **Edge / Realtime / Quantum (guilds)** | Emerging domains, community-led until funded | `shacore-iot`, `-net`, `-game`, `-corexx` |
| **Developer Relations and Docs** | Make adoption easy | Guides, examples, talks, community |
| **Support and Solutions** | Make customers successful | Support, training, architecture reviews |
| **Operations and Finance** | Keep the organisation healthy | Budget, contracts, hiring, compliance |

## 6. Hiring plan

> Headcount is staged by cash, never ahead of it. Compensation figures belong in a
> separate confidential document.

| Stage | Trigger | Roles added | Total FTE |
| --- | --- | --- | ---: |
| 0. Founding | Today | Founder(s), part-time | 1 to 3 |
| 1. Foundation | First funding or sponsorship | Senior Rust engineer (Core), Security-minded engineer, Developer advocate / technical writer | 4 to 5 |
| 2. Platform | First paid support customers | Cloud/SRE engineer, Solutions engineer, Community manager (part-time) | 7 to 8 |
| 3. Agents and Cloud | Cloud beta | Agents engineer, second Core engineer, Support engineer, Operations/finance lead | 11 to 12 |
| 4. Scale | Recurring revenue covers payroll | Domain leads for Edge and Realtime, Sales/partnerships, additional SRE and security | 15+ |

### Hiring principles

- Remote-first, asynchronous-friendly, overlapping core hours `[TO BE FILLED]`.
- Open-source contributors are the preferred hiring pool; paid maintainer time before
  new management layers.
- Structured interviews, a paid take-home or contribution trial, transparent levels.
- Diverse sourcing and inclusive job descriptions.
- Contractors and fiscal-hosted bounties are valid early tools.

## 7. Decision-making

| Decision type | Who decides | Process |
| --- | --- | --- |
| Bug fixes, small improvements | Any reviewer / maintainer | Pull request and review |
| New feature or crate, breaking change | Maintainers' Council | **RFC** in the repository, minimum 7 days of public comment, lazy consensus; vote if contested |
| Publishing a scaffold crate through the facade | Maintainers' Council | Checklist: docs, tests, security review, README, CI |
| Roadmap priorities | Steering Committee, informed by working groups | Quarterly public planning |
| Maintainer promotion or removal | Maintainers' Council | Nomination, 7-day objection window |
| Licence, trademark, governance changes | Steering Committee (supermajority) | Public comment period |
| Budget | Steering Committee | Annual budget, quarterly review, published summary |
| Security incident handling | Security Response Team | Private; see section 9 |

**Default rule:** lazy consensus. Silence for the stated period equals consent; contested
items are escalated, never silently overridden.

### RFC template (summary)

Problem, goals and non-goals, design, alternatives considered, security considerations,
compatibility, test plan, rollout. The **security considerations** and **test plan**
sections are mandatory, matching the project's evidence-backed approach.

## 8. Engineering practices

- **Branching:** trunk-based on `main`; short-lived branches; required `CI success`
  status check.
- **Review:** at least one approving reviewer; two for security-sensitive code
  (auth, crypto, CSRF, storage credentials, macros that generate guards).
- **Quality gate:** `cargo fmt`, clippy with warnings denied, feature-matrix checks
  (`cargo hack`), tests, docs build, `cargo audit`, `cargo deny`.
- **Tests as evidence:** every documented guarantee points at a test; critical guards are
  mutation-checked.
- **Release process:** lockstep versioning, publish in dependency order
  (`shacore-core`, `-macro`, `-api`, `shacore`, `shacore-cli`), tagged release, changelog,
  SBOM, signed artefacts.
- **Definition of done:** code, tests, docs, honest "verified / not verified" notes,
  changelog entry.
- **Domain gate for new crates:** a scaffold becomes public only when documented, tested
  and independently publishable.
- **Deprecation policy:** minimum one minor release notice before removal, once 1.0 is
  reached.
- **Versioning:** SemVer; 0.x releases may break with clear notes.

## 9. Security and incident response

| Item | Policy |
| --- | --- |
| Reporting | Private only (see `SECURITY.md`); never public issues |
| Acknowledgement | Within 3 business days |
| Severity levels | Critical / High / Medium / Low, following CVSS |
| Target fix windows | Critical: 7 days; High: 30 days; others: next release `[adjust]` |
| Advisories | GitHub Security Advisories plus RustSec entry when applicable |
| Coordinated disclosure | Default 90 days, shorter if actively exploited |
| Dependency monitoring | `cargo audit` and `cargo deny` in CI; Dependabot enabled |
| External audit | Commission a first independent audit before a 1.0 claim |
| Bug bounty | Consider after the first audit and once funding exists |
| Post-incident | Blameless review, published summary, regression test added |

## 10. Community programme

- **Onboarding:** "good first issue" labels, the beginner-friendly tier examples,
  contributor guide, mentor matching.
- **Mentorship:** each new maintainer mentors at least one contributor.
- **Events:** monthly community call, quarterly roadmap session, annual contributor
  summit (virtual first).
- **Recognition:** all-contributors table, release-note credits, sponsor wall.
- **Programmes:** student/early-career fellowship, hackathons per domain
  (agents, IoT, games), documentation sprints, translation drives.
- **Channels:** GitHub Discussions plus one real-time chat `[TO BE FILLED]`.
- **Domain guilds:** open groups that can start Edge, Realtime and Quantum work
  before there are paid staff.

## 11. Code of conduct and community health

- Adopt the **Contributor Covenant** (or equivalent) as `CODE_OF_CONDUCT.md`.
- A **Conduct Committee** of 3 people, independent of the SC where possible, handles
  reports confidentially.
- Enforcement ladder: private reminder, public warning, temporary suspension,
  permanent ban.
- Conflicts of interest are disclosed and the member recuses.
- Track community health: time to first response, new contributor retention,
  maintainer load, and survey results.

## 12. Finance and sponsor policy

- **Funds** are held by the fiscal host or foundation, with public, regularly
  updated budgets and expenses.
- **Spending priorities:** (1) maintainer time, (2) security audits, (3) CI and
  infrastructure, (4) community programmes, (5) marketing.
- **Sponsor tiers (illustrative):**

  | Tier | Contribution | Recognition |
  | --- | --- | --- |
  | Supporter | \$5 to \$49 per month | Name in sponsors list |
  | Bronze | \$100 per month | Logo on README |
  | Silver | \$500 per month | Logo on website, quarterly update |
  | Gold | \$2,000 per month | Prominent logo, roadmap briefing (no vote) |
  | Founding partner | Negotiated | Named recognition, joint case study |

- **Sponsor rules:** no sponsor controls roadmap, releases or licensing; sponsor
  conflicts of interest are disclosed; money is never exchanged for security-disclosure
  priority.
- **Transparency:** annual report with income, spending, headcount and security
  summary.
- **Controls:** two-person approval for payments above a threshold `[TO BE FILLED]`;
  annual independent review once income exceeds a threshold.

## 13. Communication

| Purpose | Channel | Norm |
| --- | --- | --- |
| Design and decisions | Issues, RFCs, Discussions | Public, written, searchable |
| Day-to-day collaboration | Chat | Async-first; decisions get written down |
| Security | Private reports and a restricted channel | Need-to-know |
| Announcements | Blog, newsletter, social | Release notes honest about limits |
| Meetings | Community call, working-group calls | Agenda and notes published |

Writing is the default medium: decisions that exist only in a call do not exist.

## 14. Culture and ways of working

- **Honesty first:** call out what is unverified; no "should work" in docs.
- **Care over speed** on security-sensitive code; speed everywhere else.
- **Kindness and directness:** critique code, never people.
- **Ownership:** each crate has an owner and a backup.
- **Sustainable pace:** no heroics, rotate on-call, protect maintainers from burnout.
- **Learn in public:** blameless retrospectives and published post-mortems.
- **Inclusive by design:** clear docs, plain language, time-zone-aware scheduling.

## 15. Policies and documents to create

| Document | Purpose | Priority |
| --- | --- | --- |
| `CONTRIBUTING.md` | How to contribute; DCO sign-off | High |
| `CODE_OF_CONDUCT.md` | Community standards | High |
| `GOVERNANCE.md` | Condensed version of sections 3, 4 and 7 | High |
| `MAINTAINERS.md` | Current maintainers and domains | High |
| `ROADMAP.md` | Public phased roadmap | High |
| `CHANGELOG.md` | Release history | High |
| `SECURITY.md` | Already exists; add contact and advisory process | High |
| Open-source pledge | Licence and openness commitments | High |
| Trademark policy | Fair use of names and logos | Medium |
| RFC process and template (`rfcs/`) | Design decisions | Medium |
| Sponsor and finance policy | Section 12, published | Medium |
| Privacy and telemetry policy | No telemetry by default | Medium |
| Hiring and levels guide | Transparency | Low (later) |

## 16. First 90 days

**Days 1 to 30: Foundations**
- Fill the `[TO BE FILLED]` fields in `ABOUT_SHACOREDEV.md` (names, links, contacts).
- Add `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `GOVERNANCE.md`, `MAINTAINERS.md`.
- Decide on legal structure; open a fiscal-host account and sponsorship page.
- Protect `main`; require `CI success`; turn on Dependabot and private vulnerability
  reporting.
- Run CI on GitHub for the first time; fix what breaks.

**Days 31 to 60: Verification and publishing**
- Verify the Docker image, compose stack and Kubernetes overlays on a real cluster.
- Run `Bucket::check_access()` against real S3/GCS/Azure staging buckets.
- Resolve doc inconsistencies; publish `ROADMAP.md`.
- Publish the first crates in dependency order.

**Days 61 to 90: Community and customers**
- Open "good first issues"; hold the first community call.
- Recruit 5 design partners and record their feedback publicly.
- Commission scoping of the first external security review.
- Publish the open-source pledge and a draft trademark policy.
- Hold the first quarterly planning session and publish the results.

---

*Review this plan every six months, or at each hiring stage, and record changes in the
repository history.*
