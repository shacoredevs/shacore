# Tier 1 — a single-service app: the todo app

The smallest shacore application: **one Cargo package, one service**. It is the
starting point recommended by [`SHACORE_APP_STRUCTURE.md`](../../SHACORE_APP_STRUCTURE.md)
("Tier 1"). Read it with the guide open beside it.

## What it shows

| Feature | Where |
| --- | --- |
| `#[shacore::main]` (no `tokio` dependency) | `src/main.rs` |
| `#[shacore::api]` routes, **private by default** | `src/todos/mod.rs` |
| `public` routes (`/about`) | `src/todos/mod.rs` |
| `#[shacore::service]` grouping routes in the API docs | `src/todos/mod.rs` |
| `#[shacore::model]` data shapes (no `serde` dependency) | `src/todos/model.rs` |
| `#[shacore::auth]` API-key authentication | `src/auth.rs` |
| Config files + secrets from the environment | `config/`, `.env.example`, `src/config.rs` |
| Security settings from config (CORS, body limit, rate limit) | `src/config.rs` |
| A JSON-file "database" with sample data | `src/todos/store.rs`, `data/seed/` |
| Dummy PostgreSQL setup + migration (for later) | `db/setup.sql`, `migrations/` |

Look at `Cargo.toml`: the only dependency is `shacore`.

## Layout

```
tier1-todo-app/
├── Cargo.toml          one package = one service
├── config/             default.toml, production.toml (no secrets!)
├── data/seed/          sample data; data/todos.json is created on first start
├── db/setup.sql        dummy database setup (reference)
├── migrations/         dummy SQL migration (reference)
├── scripts/smoke.sh    calls every route with curl
├── .env.example        the environment variables the app reads (placeholders)
└── src/
    ├── main.rs         starts the service, nothing else
    ├── config.rs       typed settings
    ├── auth.rs         who is calling?
    └── todos/          the "todos" capability
        ├── mod.rs      routes
        ├── model.rs    data shapes + validation
        └── store.rs    where data is kept
```

## Run it

```bash
export TODO_API_KEY=$(openssl rand -hex 32)   # any long random string
cargo run                                      # listens on 0.0.0.0:8080
```

In another terminal:

```bash
curl localhost:8080/about                                   # public: works
curl localhost:8080/todos                                   # private: 401
curl -H "X-API-Key: $TODO_API_KEY" localhost:8080/todos    # 200 + the sample todos
curl -H "X-API-Key: $TODO_API_KEY" -H 'content-type: application/json' \
     -d '{"title":"try shacore"}' localhost:8080/todos     # 201 Created
scripts/smoke.sh http://localhost:8080                     # every route, with checks
```

## Try these

* Remove `public` from `/about`, restart, and call it: it is now private.
* Run `shacore check` in this folder: it verifies the layout rules.
* Run `shacore sdk --lang ts` to generate a typed TypeScript client.
* Set `SHACORE_ENV=production` to switch logs to JSON and load `config/production.toml`.

## From here

When one capability needs its own failure or scaling behaviour, move to
**Tier 2** (`../tier2-hotel-booking`): the same ideas, one directory per service.
