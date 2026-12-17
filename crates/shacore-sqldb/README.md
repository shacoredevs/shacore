# shacore-sqldb

`Database`: a Postgres pool over `sqlx`, configured from `{NAME}_DATABASE_URL` or `DATABASE_URL`. Deliberately Postgres-specific. `publish = false` for now.

## Example

```rust
use shacore_sqldb::Database;

let db = Database::from_env("widgets").await?;
sqlx::query("SELECT 1").execute(db.pool()).await?;
```

A missing URL yields `ShacoreError::Config`; an unreachable one yields `ShacoreError::Infra` — match on them to degrade gracefully vs. fail startup. Real-Postgres test is `#[ignore]`d; run with `DATABASE_URL=... cargo test -p shacore-sqldb -- --ignored`.

## Migrations, pool sizing, readiness

```rust
// ./migrations/20261209000000_create_widgets.sql, embedded at compile time:
db.migrate(&sqlx::migrate!("./migrations")).await?;   // or db.migrate_from_dir("migrations")
db.ping().await?;                                      // for /readyz-style checks

let db = Database::connect_with(&url, PoolOptions { max_connections: 10, ..Default::default() }).await?;
```

`migrate` applies pending files in order, is idempotent, serialises concurrent replicas
(advisory lock) and **refuses an edited, already-applied migration** (checksum mismatch).
Add a new higher-numbered file instead of editing an old one.

Part of the [shacore](../../README.md) workspace; start with [`GETTING_STARTED.md`](../../GETTING_STARTED.md).

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
