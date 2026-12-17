# Shipping shacore to the cloud

This describes the current (manual/scripted) deployment path, and how it
maps onto what `shacore-cloud` is meant to automate once it's implemented.

## The pipeline, today

```
 local dev          CI (push/PR)           CI (main/tag)              CD (manual dispatch)
┌───────────┐      ┌─────────────┐       ┌──────────────┐          ┌───────────────────┐
│  docker   │      │  ci.yml     │       │  docker.yml   │          │  deploy.yml        │
│  compose  │ ───▶ │  compile +  │  ───▶ │  build +      │  ───▶    │  kustomize build + │
│  up       │      │  test + lint│       │  push to GHCR │          │  kubectl apply     │
└───────────┘      └─────────────┘       └──────────────┘          └───────────────────┘
                                                                       (dev | production,
                                                                        environment-gated)
```

1. **Local**: `docker compose up --build` runs the service against real
   Postgres/Redis containers — the same infra shape it'll see in the
   cluster, not mocks. This is the manual stand-in for `shacore dev`
   (see `shacore-cli/src/dev_server`, currently a TODO).
2. **CI on every push/PR** (`ci.yml`): compiles, tests, lints. `docker.yml`
   additionally builds (not pushes) the image on PRs, so a broken
   `Dockerfile` fails before merge, not on deploy day.
3. **CI on `main`/tags** (`docker.yml`): builds a multi-arch (amd64+arm64)
   image and pushes it to `ghcr.io/<org>/shacore-<service>`, tagged by
   branch, semver, and short SHA.
4. **CD, manually triggered** (`deploy.yml`): a human picks an environment
   (`dev` or `production`) and an image tag, and the workflow renders
   `k8s/overlays/<env>` via `kustomize` and applies it. `production` is a
   GitHub Environment with required reviewers — nothing reaches it without
   sign-off.

## Why manual CD, not fully automatic

Auto-deploying every merge to `main` straight to production is fine once
you have real health checks, rollback tooling, and traffic-shifting in
place. Right now `/readyz` is a stub (see `shacore-api::router` — it can't
yet tell you the DB pool is actually connected), so a bad deploy would
currently roll out with a "ready" pod that isn't. Keep CD manual/gated
until `Context` grows real dependency-readiness tracking.

## Kubernetes layout

```
k8s/
├── base/                  # Environment-agnostic: Deployment, Service,
│                          # ConfigMap, HPA, PodDisruptionBudget
└── overlays/
    ├── dev/                # 1 replica, no HPA/PDB, relaxed resources
    └── production/          # 3+ replicas, HPA (3-20), Ingress+TLS,
                              # tighter resource requests/limits
```

Secrets are **never** committed — `secret.example.yaml` in each overlay
documents the shape expected, but real values should come from your cloud
provider's secret manager (AWS Secrets Manager / GCP Secret Manager / Azure
Key Vault) via something like External Secrets Operator, or from
sealed-secrets/SOPS if you're not on a managed cloud.

## Choosing a target cloud

Nothing here is tied to a specific provider on purpose — `Ingress` uses a
generic `nginx` ingress class and `cert-manager` annotation rather than an
ALB/Cloud Load Balancer-specific resource. When you pick a target:

| Provider | What changes |
| --- | --- |
| AWS (EKS) | Swap ingress annotations for AWS Load Balancer Controller; use IRSA instead of a mounted kubeconfig secret for CD auth |
| GCP (GKE) | Use Workload Identity instead of a static `KUBE_CONFIG` secret; GKE Ingress or keep nginx |
| Azure (AKS) | AKS-managed nginx add-on or App Gateway Ingress Controller |
| Self-hosted / bare metal | What's here now works close to as-is |

## Where `shacore-cloud` fits

Everything above is hand-authored YAML plus hand-written workflow logic.
That's exactly the gap `crates/shacore-cloud` (see `manifests::generate()`)
is meant to close — the long-term vision from the original design doc:

> Connects git pushes to automated provisioning, telemetry monitoring,
> tracing, and secret management.

Concretely, the intended progression:

1. **Now**: `k8s/base` and `k8s/overlays/*` are static, hand-maintained.
2. **Next**: `shacore-cloud::manifests::generate()` starts *emitting* these
   same manifests from the infra metadata `shacore-macro` already collects
   at compile time (`#[shacore::api]` registrations, plus a future
   `#[shacore::database]`/`#[shacore::pubsub]` attribute set) — so a
   Postgres dependency declared in Rust source becomes a `StatefulSet` +
   `Secret` reference without anyone hand-writing YAML.
3. **Later**: `shacore deploy` (currently a TODO stub in
   `shacore-cli/src/commands/cloud.rs`) replaces `deploy.yml`'s manual
   `kustomize`/`kubectl` calls entirely — the CLI generates the manifests,
   diffs against cluster state, and applies, all from one command, with
   `shacore-cloud` as the library it calls into.

Until step 2 exists, the hand-written manifests here are the reference
implementation of what the generator needs to reproduce — keep `k8s/base`
as the ground truth to test the generator's output against once it exists,
rather than deleting it.
