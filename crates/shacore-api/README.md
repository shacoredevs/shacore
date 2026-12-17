# shacore-api

The HTTP engine on Axum: route registry, `engine::serve`/`serve_with`, `ApiError`/`ErrCode`, `Header<T>`/`Cookie<T>` extractors, `AuthData<T>`, OpenAPI generation from handler signatures (params, bodies, responses, auth, errors, service tags; schemas via `schemars`), `/healthz` + `/readyz`, graceful shutdown, **secure-by-default hardening** (`security`: headers, body/time limits, CORS, panic containment, request IDs; `ratelimit`; `metrics`), auth building blocks (`jwt`, `password`), and `clients::ServiceClient` for calling other services of the same application (shared pool, SSRF-safe paths, no redirects). Re-exports `axum`, `axum_extra`, `garde`, `tower_http`, `futures_util`.

## Example

```rust
use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    let ctx = Context::from_env("svc")?;
    shacore::api::engine::serve(ctx.clone(), ctx.config().bind_addr).await?;
    Ok(())
}
```

## Production defaults

Every service gets, with no code: a 2 MiB body limit, 30 s timeout, security headers,
panic containment, redacted 5xx messages and `X-Request-Id`. Opt in (env or
`SecurityConfig`) to CORS, per-IP rate limiting, HSTS and Prometheus `/metrics`:

```rust
use shacore::api::{engine, security::SecurityConfig, ratelimit::RateLimitConfig};

engine::serve_with_security(
    ctx.clone(), ctx.config().bind_addr,
    SecurityConfig::default()
        .cors_origins(["https://app.example.com"])
        .rate_limit(RateLimitConfig::per_minute(120))
        .metrics(Some("scrape-token")),
    |router| router,
).await?;
```

`jwt` (HS256, `alg:none` rejected, `exp` required) and `password` (Argon2id) are on by
default; disable with `default-features = false` if unused. See
[`SECURITY.md`](../../SECURITY.md) and [`PRODUCTION.md`](../../PRODUCTION.md).

Depend on the `shacore` facade (`features = ["api"]`), not this crate. See `GETTING_STARTED.md`.

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
