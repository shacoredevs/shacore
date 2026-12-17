# shacore-cron

Scheduled jobs for shacore services: `Scheduler`, `Schedule::every(..)` and
`Schedule::cron("…")`. `publish = false` for now, like the other infrastructure crates.

```rust
use std::time::Duration;
use shacore_cron::{Schedule, Scheduler};

let scheduler = Scheduler::new()
    .job("refresh-cache", Schedule::every(Duration::from_secs(300)), || async {
        Ok::<_, std::io::Error>(())            // any `Display` error is logged + counted
    })
    .job("nightly-report", Schedule::cron("30 2 * * *")?, || async { Ok::<_, std::io::Error>(()) })
    .exclusive(cache);                         // optional: one replica per tick (Redis cache)

let stats = scheduler.stats();                 // clone-able counters, e.g. for a status endpoint
tokio::spawn(scheduler.run(shutdown_signal));  // runs until the future completes, then drains
```

## Behaviour you can rely on (each is a test)

| Behaviour | Detail |
| --- | --- |
| Wall-clock aligned | `every(5 min)` fires at :00, :05, :10… regardless of start time, so replicas agree on ticks |
| No overlap (per process) | A tick that arrives while the previous run is still going is skipped and counted |
| Failure isolation | `Err`, panic and timeout are logged and counted; other jobs and later ticks are unaffected |
| Bounded runs | `job_timeout` (default 10 min) cancels a hung run |
| Graceful shutdown | No new runs after the signal; in-flight runs get `shutdown_grace` (default 30 s) |
| Once per tick across replicas | With `.exclusive(cache)` each tick is claimed with an atomic `SET NX` (tested with two independent Redis connections) |

Cron expressions are **UTC**; 5 fields (`min hour dom month dow`) or 6 with leading seconds;
ranges, steps, lists, names (`MON`) and aliases (`@hourly`) work.

## Know the limits

- **Not durable.** Nothing is persisted; ticks missed while the process was down are not replayed
  and there are no retries. For retried, at-least-once work publish a message from the job
  (`shacore-pubsub`).
- **Exclusivity is best-effort.** At-most-once per tick: if the claiming replica dies mid-run the
  tick is lost. If Redis is unreachable the job runs anyway (a warning is logged) — availability
  over exclusivity — so make jobs idempotent. A job that outlives its period can overlap across
  replicas (the overlap guard is per process).
- **No time zones** other than UTC yet.

Real-Redis test: `REDIS_URL=redis://localhost:6379 cargo test -p shacore-cron -- --ignored`.

Part of the [shacore](../../README.md) workspace.

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or
[MIT license](../../LICENSE-MIT) at your option.
