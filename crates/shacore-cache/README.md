# shacore-cache

`Cache`: get/set/set_with_ttl/delete/exists over Redis, or an in-memory backend for dev/tests. A miss is `Ok(None)`. `publish = false` for now.

## Example

```rust
use shacore_cache::Cache;
use std::time::Duration;

let cache = Cache::from_env("widgets").await.unwrap_or_else(|_| Cache::in_memory());
cache.set_with_ttl("k", "v", Duration::from_secs(60)).await?;
```

The Redis path was verified against a real local Redis through `examples/mvp-api-service`; its `#[ignore]`d test runs with `REDIS_URL=... cargo test -p shacore-cache -- --ignored`.

## Claiming a key once: `set_if_absent`

```rust
if cache.set_if_absent("lock:nightly-report", "replica-1", Duration::from_secs(60)).await? {
    // we won; the key expires by itself, so a crashed winner can't block everyone forever
}
```

Atomic across processes on Redis (`SET key value NX PX`), atomic within the process on the
in-memory backend. `shacore-cron` uses it to run each scheduled tick on exactly one replica.

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
