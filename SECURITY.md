# Security

This document covers (1) how to report a vulnerability, (2) what shacore protects you
from **by default**, (3) what it deliberately leaves to you, and (4) known limitations.
Every claim in the "by default" table is backed by an automated test — the file in
parentheses — so you can check rather than trust.

## Reporting a vulnerability

Please **do not** open a public issue. Email the maintainers (see the repository's
`SECURITY` contact on GitHub, and the contacts listed in
[`ABOUT_SHACOREDEV.md`](./ABOUT_SHACOREDEV.md#13-support-and-contact)) with a description and reproduction steps. We aim to
acknowledge within 3 business days.

## What you get by default

Applied by `engine::serve` / `serve_with` to *every* service, with no code:

| Threat | Mitigation | Verified by |
| --- | --- | --- |
| Oversized request bodies (memory exhaustion) | 2 MiB cap, `413`; axum's own default limit raised in step so a larger configured cap actually works | `security.rs` tests |
| Slowloris / hung handlers tying up capacity | 30 s per-request deadline → JSON `504` | `security.rs` |
| Handler panic → dropped connection or leaked message | `CatchPanicLayer`: generic JSON `500`, panic text only in server logs | `security.rs`, `tests/production_stack.rs` |
| Leaking internals in error responses (SQL errors, hostnames, paths) | `internal`/`unknown`/`data_loss` `ApiError` messages are logged and replaced by `"internal server error"` for the client | `error.rs`, `tests/production_stack.rs` |
| Clickjacking, MIME sniffing, referrer leakage | `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, restrictive `Content-Security-Policy`, `Permissions-Policy` | `security.rs` |
| Cross-origin abuse from browsers | CORS **disabled** unless you list origins; wildcard + credentials refused at startup | `security.rs` |
| Brute force / request floods | Optional per-IP token bucket (429 + `Retry-After`), bounded memory, `X-Forwarded-For` ignored unless you declare trusted proxies (so it can't be spoofed), probes exempt | `ratelimit.rs`, `tests/production_stack.rs` |
| Weak password storage | `shacore::api::password`: Argon2id (OWASP parameters), unique salt per hash, 1 KiB input cap, constant-time verify | `password.rs` |
| Token forgery / algorithm confusion | `shacore::api::jwt`: HS256 only (`alg:none` rejected), `exp` required, ≥32-byte secret enforced, optional issuer/audience, secret never printed by `Debug` | `jwt.rs` |
| Timing attacks on secrets | `security::constant_time_eq`; used for the `/metrics` token | `metrics.rs` |
| Username enumeration via response time | `password::burn_time` for the unknown-user path | `password.rs`, example `login` |
| Auth middleware leaking into open routes | Auth handler never rejects; only private routes (no `public`) are guarded | `tests/auth_does_not_leak.rs` |
| A forgotten attribute exposing an endpoint | **Private by default**: a route is guarded (`401`/`403`) unless marked `public`; `public` + `roles` is a compile error; private routes with no `#[shacore::auth]` registered panic at start-up (fail closed) | `tests/private_by_default.rs`, `tests/fail_closed.rs` |
| Role bypass | `roles = [...]` checked by the generated guard against `Identity::roles()`; wrong role → `403` | `tests/private_by_default.rs`, `auth.rs` |
| Cross-site request forgery on cookie sessions | `shacore::api::csrf`: signed double-submit token + `Origin` allowlist; unsafe methods carrying cookies need a matching `X-CSRF-Token`; attacker-planted cookies fail the signature. Opt-in (`SecurityConfig::csrf` or `SHACORE_CSRF_SECRET`) | `csrf.rs` (mutation-checked) |
| Metric label explosion (a DoS on your monitoring) | Labels use the route *template*; unknown paths collapse to `unmatched` | `metrics.rs`, `tests/production_stack.rs` |
| Path traversal via storage keys / filenames | `Bucket::local` cannot escape its root; the example also reduces filenames to a safe basename and serves uploads as `attachment` | `shacore-storage` tests, example tests |
| Misconfiguration silently weakening security | Bad `SHACORE_*` values and unsafe combinations stop startup | `security.rs` |

## What stays your responsibility

shacore gives you safe building blocks; these decisions are inherently app-specific:

- **TLS.** The engine serves plain HTTP. Terminate HTTPS at your ingress / load balancer
  (the Kubernetes `k8s/` overlay does this), then set `SHACORE_HSTS=1`.
- **Authorization.** `AuthData<T>` proves *who*; checking *what they may do* (ownership, roles)
  belongs in your handlers. A resource lookup like `GET /widgets/:id` must check the caller
  owns it, or you have an IDOR.
- **SQL injection.** Always pass values with `.bind(...)` (as the example does), never
  `format!` them into SQL.
- **Input validation.** Use `garde` on every request body (the example shows the pattern).
- **Secrets.** Provide `SHACORE_JWT_SECRET`, database URLs etc. from a secret manager;
  never commit them. Rotating the JWT secret invalidates all tokens.
- **CSRF.** Bearer tokens sent in an `Authorization` header are not sent automatically by
  browsers, so they are not CSRF-prone. If you authenticate with **cookies** instead, add
  `SameSite=Lax/Strict` and a CSRF token.
- **Dependencies.** CI runs `cargo audit` and `cargo deny` (`.github/workflows/ci.yml`,
  `deny.toml`); keep them green.

## Credentials for cloud storage

Credentials are handled as `Secret` values (redacted `Debug`, never in error text), a
placeholder such as `REPLACE_ME` aborts startup, plain-`http` endpoints need an explicit
opt-in, and ambient credentials (IAM role / workload identity) are the recommended
production setup because they leave no long-lived key to leak. Never commit a `.env`
(it is git-ignored; `.env.example` is the template).

## Service-to-service calls

`ServiceClient` (`shacore::clients`) resolves a service's address from
`SHACORE_SERVICE_<NAME>_URL`, never from source. It accepts only `http`/`https` base URLs with
no embedded credentials, query or fragment, and never logs or reports a rejected value. The
request path must start with a single `/` and may not contain `..` segments, backslashes,
whitespace or control characters, so user input placed in a path cannot redirect a call to
another host (SSRF). Redirects are not followed, so a bearer token you attach cannot be
forwarded elsewhere. Timeouts are bounded by default. Use `https` between services that
cross a network you do not control; the client does not add authentication for you, so
authenticate callers in the receiving service.

## Cookie sessions, CSRF and gateways

* Authenticate APIs with `Authorization: Bearer` when you can: browsers never add it on
  their own, so CSRF does not apply. If you use a cookie, mark it `HttpOnly`,
  `SameSite=Strict` and `Secure`, **and** enable CSRF (see GETTING_STARTED).
* The CSRF secret (`SHACORE_CSRF_SECRET`, ≥ 32 bytes) comes from the environment or your
  secret store, never from a file in git; the config's `Debug` output redacts it.
* `SHACORE_CSRF_INSECURE_COOKIE=1` removes the `Secure` flag for local http testing only.
* In a gateway + internal services layout (`examples/tier3-ecommerce-platform`), apply
  CORS, CSRF and per-visitor rate limits **at the gateway**, forward only an allowlist of
  paths and headers, never forward `/internal/*`, and keep the internal services on a
  private network: they trust the gateway.
* Service-to-service routes should require a dedicated role (the example uses a
  short-lived token with role `service`) in addition to being unreachable from outside.

## Known limitations (be aware before relying on them)

- **Rate limiting is per process.** N replicas ⇒ up to N× the limit, and restarts reset
  it. It is abuse protection, not a billing quota — enforce hard quotas at the gateway.
- **JWTs are stateless.** There is no revocation list or refresh-token flow; keep
  `SHACORE_JWT_TTL_SECS` short. HS256 is symmetric: every service that *verifies* a token
  can also *mint* one. For multi-party setups you'd want asymmetric keys (not yet provided).
- **`#[shacore::model]` cannot rewire `garde`.** Its derive has no `crate =` option, so
  request validation still needs a direct `garde` dependency (the one exception to
  "only `shacore` in Cargo.toml").
- **Oversize-body errors** come from the underlying layer as plain `413` (not the JSON error shape).
- **The CSP default (`default-src 'none'`) suits a JSON API.** If the same service serves
  HTML (e.g. `/static`), relax it with `SecurityConfig::content_security_policy(...)`.
- **No automated third-party security audit has been performed.** The test suite is evidence,
  not a certification.
