# Production readiness

A checklist for taking a shacore service from `cargo run` to production, plus an honest
statement of what has and hasn't been verified in *this* repository. Read
[`SECURITY.md`](./SECURITY.md) alongside it.

## Verified in this repo (automated tests and live runs)

- `shacore check` layout rules: unit tests over synthetic metadata plus end-to-end runs of the real binary and `cargo metadata` on throw-away apps of all three tiers, a violating app, and fresh scaffolds.
- Private-by-default routes (`401`/`403`/allowed matrix with real macros, an `Identity` impl and a
  fail-closed start-up check, plus a mutation check that unguarded private routes fail the tests) and
  CSRF (unit tests, plus a mutation check that skipping signature verification is caught).
- The three example applications in `examples/` were each started for real and driven by their
  `scripts/smoke.sh` (tier 3 through its gateway: roles, cookie + CSRF, CORS preflight, allowlist and
  path-trick refusals, uploads, stock reservation, scheduled refresh; also with a local Redis).
- Security headers, body limits, timeouts, panic containment, error redaction, CORS,
  rate limiting, request IDs, metrics — unit tests plus `tests/production_stack.rs`, which
  drives the real macro-registered router.
- JWT + Argon2id login flow, end to end with `curl` against `examples/mvp-api-service`
  (login, `/me`, forged token → 401, 413 on a big body, 429 + `Retry-After`, `/metrics` token).
- Postgres (migrations apply, are idempotent, and reject an edited migration — run with
  `cargo test -p shacore-sqldb -- --ignored` against a real database), Redis cache, local
  object storage.

- Dependency audit: `cargo audit` exits 0 (run 2026-12-11) after `cargo update` and moving the
  optional `otel` feature to OpenTelemetry 0.33 (which removed the vulnerable `h2 0.3`). Two
  advisories (`libsqlite3-sys`, `rsa`) remain in `Cargo.lock` only because of sqlx drivers we don't
  enable; they are never compiled and are explicitly ignored with the evidence in `.cargo/audit.toml`.
  A few *unmaintained* warnings (e.g. `chrono`, `paste`, `heapless 0.7` via `garde`) are informational.
- OTLP trace export (`otel` feature): a test confirms the exporter connects to the configured endpoint
  (and fails when no span is emitted); not yet run against a real OpenTelemetry Collector.

- Scheduled jobs and pub/sub: unit/behaviour tests, a mutation check that exclusivity really fails
  without `.exclusive`, a real-Redis test of cross-connection locking, and the full delivery suite run
  against real Redis Streams (retry, dead-letter, competing consumers, abandoned-message recovery),
  plus two live instances of the example splitting cron ticks. That live run exposed (and a regression
  test now guards) a Redis read-timeout race that could strand a delivered message.

- The generated OpenAPI spec validates against the OpenAPI 3.0 schema (`openapi-spec-validator`;
  run it yourself with `SHACORE_SPEC_OUT=spec.json cargo test -p shacore-api --test openapi_spec`).
  The generated TypeScript client compiles under `tsc --strict` and was exercised against the
  running example (login, bearer auth, validation errors, 404s, multipart upload/download).

- Production logs are JSON (checked on the running example: one object per line, request
  fields at the top level), the access log carries the route pattern and never the query
  string, and a mistyped `APP_*` setting aborts startup naming the key but not the value.

## **Not** yet verified (do these before relying on them)

- `ServiceClient` is tested against a local HTTP/1.1 test server only (success, shared pool,
  redirect refusal, path and configuration rejection). `https` between services, behaviour
  under real network faults, and propagation of the request id/credentials are not covered.

- Only a TypeScript SDK is generated (no Rust/Python/Go). Header and cookie extractors
  (`Header<_>`, `Cookie<_>`) are not documented as parameters; auth is always described as a
  bearer token. Spec generation has been checked on the example service, not on large APIs.

- The example applications store data in JSON files and keep object storage on local disk. Their
  `db/` and `migrations/` folders are dummy SQL that has not been applied to a database, and cloud
  object storage (S3/GCS/Azure) has only ever been exercised with placeholder configuration.
- CSRF and `Secure` cookies were driven over plain http with `SHACORE_CSRF_INSECURE_COOKIE=1`; the
  `Secure` flag over real https behind a TLS-terminating ingress is not verified. Rate limiting behind
  the example gateway is per gateway process.
- GitHub Actions workflows (`.github/workflows/*`) have never run on GitHub.
- Both kustomize overlays (`dev`, `production`) render with `kustomize build`, and CI now
  runs the real-Postgres/Redis tests and renders the manifests on every PR.
- The service starts and serves `/healthz` as an unprivileged user in a read-only working
  directory (what the container and pod do). Uploads go to `APP_UPLOADS_DIR` (image default
  `/data/uploads`, an `emptyDir` in k8s: per-pod and lost on restart, so use a real bucket
  for anything that must persist or be shared).
- NOT verified: the `Dockerfile` has never been built, `docker-compose.yml` never run, and the
  manifests never applied to a cluster (no Docker daemon or cluster in the dev sandbox). The
  first GitHub Actions run of `docker.yml` is the real test. The Dockerfile Rust version was
  bumped from 1.82 to 1.97 to match what the code is built with; confirm the
  `cargo-chef` tag exists.
- Rate limiting is per pod, so with N replicas the effective limit is up to N times
  `SHACORE_RATE_LIMIT_PER_MINUTE`.
- S3 / GCS / Azure storage: **no request has ever been made to the real services.** What *is*
  verified (against a local fake endpoint, with dummy credentials): configured S3/Azure
  credentials sign the request (SigV4 / SharedKey), the secret never goes on the wire,
  anonymous access sends no signature, a `403` surfaces as an error, and no error text
  contains a secret. Not verified: that real S3/GCS/Azure accept the requests, GCS
  authentication (service-account JWT exchange), Azure managed identity, S3 multipart for
  large objects, and every IAM/permission setup. Run `Bucket::check_access()` against your
  real bucket in staging before relying on it.
- `shacore-cron` and `shacore-pubsub` have not been load-tested, and pub/sub has no cap on redeliveries of a message that crashes the whole process (see its README). Jobs/handlers must be idempotent.
- Nothing has been load-tested; the rate limiter and metrics lock are simple mutexes.
- Packaging: `cargo publish --dry-run` passes for `shacore-core` and `shacore-macro`; the other three can only be dry-run once their dependencies exist on crates.io, so publish in this order: `shacore-core`, `shacore-macro`, `shacore-api`, `shacore`, `shacore-cli`. The five names returned 404 on crates.io (appear unclaimed) on 2026-12-09.
- Not yet published to crates.io; `shacore app create` templates reference the crates.io
  dependency, so use a git/path dependency until the first release.

## Pre-launch checklist

**Configuration**
- [ ] `SHACORE_JWT_SECRET` set from a secret manager (≥ 32 random bytes) if you use JWTs.
- [ ] `SHACORE_JWT_TTL_SECS` is short (minutes to an hour).
- [ ] `SHACORE_CORS_ORIGINS` lists exactly your front-end origins (or is unset).
- [ ] `SHACORE_RATE_LIMIT_PER_MINUTE` set; stricter limits on `/login`-style routes at the gateway.
- [ ] `SHACORE_TRUST_PROXY_HOPS` equals the number of proxies in front of the service.
- [ ] `SHACORE_HSTS=1` once HTTPS is terminated in front.
- [ ] `SHACORE_MAX_BODY_BYTES` / `SHACORE_REQUEST_TIMEOUT_SECS` sized to your largest legitimate request.

**Data**
- [ ] Schema managed by `Database::migrate` with committed, never-edited migration files.
- [ ] Pool size × replicas < Postgres `max_connections` (`Database::connect_with`).
- [ ] Database user has only the privileges the service needs.

**Observability**
- [ ] `SHACORE_METRICS=1` with `SHACORE_METRICS_TOKEN`, scraped by Prometheus, or the endpoint
      reachable only from inside the cluster.
- [ ] Alerts on `http_requests_total{status=~"5.."}` rate and p99 of `http_request_duration_seconds`.
- [ ] Logs shipped somewhere searchable; clients can correlate using the `X-Request-Id` response header.
- [ ] Liveness → `/healthz`, readiness → `/readyz` in your orchestrator.

**Background work**
- [ ] Every cron job and pub/sub handler is idempotent (at-least-once / at-most-once-per-tick semantics).
- [ ] Cron jobs use `.exclusive(redis_cache)` if you run more than one replica.
- [ ] Subscriptions are created at start-up, before publishers run; `visibility_timeout` exceeds worst-case retry time (checked by `validate`).
- [ ] Something watches the `<topic>:dlq` streams (or `PubSub::dead_letters`) and alerts.

**Delivery**
- [ ] CI green on GitHub (`CI success` required on `main`).
- [ ] Image builds and runs: `docker build` + `docker run` and hit `/healthz`.
- [ ] `kustomize build k8s/overlays/production` applied to a staging cluster first.
- [ ] `cargo audit` and `cargo deny check` clean.

## Environment variable reference

| Variable | Default | Meaning |
| --- | --- | --- |
| `SHACORE_BIND_ADDR` | `0.0.0.0:8080` | Listen address |
| `SHACORE_MAX_BODY_BYTES` | `2097152` | Max request body |
| `SHACORE_REQUEST_TIMEOUT_SECS` | `30` | Per-request deadline; `0` disables |
| `SHACORE_SECURITY_HEADERS` | on | `0` disables baseline security headers |
| `SHACORE_HSTS` | off | `1` adds `Strict-Transport-Security` |
| `SHACORE_CORS_ORIGINS` | unset (off) | Comma-separated origins, or `*` |
| `SHACORE_CORS_CREDENTIALS` | off | Allow credentials (needs explicit origins) |
| `SHACORE_RATE_LIMIT_PER_MINUTE` | unset (off) | Sustained requests/min per client IP |
| `SHACORE_RATE_LIMIT_BURST` | = per-minute | Bucket size |
| `SHACORE_TRUST_PROXY_HOPS` | `0` | Reverse proxies appending to `X-Forwarded-For` |
| `SHACORE_CSRF_SECRET` | unset (CSRF off) | Enables CSRF protection; ≥ 32 bytes |
| `SHACORE_CSRF_ORIGINS` | = CORS origins | Comma-separated `Origin`s accepted on unsafe requests |
| `SHACORE_CSRF_INSECURE_COOKIE` | off | `1` drops the `Secure` cookie flag (local http only) |
| `SHACORE_SERVICE_<NAME>_URL` | — | Base URL of service `<NAME>` for `ServiceClient` |
| `SHACORE_METRICS` | off | `1` serves Prometheus `/metrics` |
| `SHACORE_ACCESS_LOG` | on | `0` disables the per-request access log line |
| `SHACORE_LOG_FORMAT` | `json` in production, else `pretty` | Log line format |
| `SHACORE_METRICS_TOKEN` | unset | Bearer token required for `/metrics` |
| `SHACORE_JWT_SECRET` | — | HS256 secret (≥ 32 bytes); required by `JwtConfig::from_env` |
| `SHACORE_JWT_ISSUER` / `SHACORE_JWT_AUDIENCE` | unset | Stamped and enforced when set |
| `SHACORE_JWT_TTL_SECS` | `3600` | Token lifetime |
| `SHACORE_INTROSPECT` | unset | Print OpenAPI JSON and exit (used by `shacore build`) |
| `SHACORE_SERVICE_NAME` / `SHACORE_API_VERSION` | `shacore-service` / `0.1.0` | `info.title` / `info.version` in the generated spec |
| `DATABASE_URL` / `<NAME>_DATABASE_URL` | — | Postgres (`Database::from_env`) |
| `REDIS_URL` / `<NAME>_REDIS_URL` | — | Redis (`Cache::from_env`) |

## Metrics reference

`GET /metrics` (Prometheus text format): `http_requests_total{method,route,status}`,
`http_request_duration_seconds{method,route}` (histogram, buckets 5 ms – 10 s),
`http_requests_in_flight`. `route` is the route template, never the raw URL.
