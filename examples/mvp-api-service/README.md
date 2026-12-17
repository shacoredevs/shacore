# mvp-api-service

The project's living integration test: every shacore feature built so far, wired up
together in one real, runnable service. If `cargo run` or `cargo test --workspace`
breaks here, something in the framework broke — not just this example.

New to shacore? **[`../../GETTING_STARTED.md`](../../GETTING_STARTED.md)** builds this
exact service up one feature at a time, with the reasoning behind each piece. This
README documents the finished result: every route, every environment variable, and
how to run it with or without real infrastructure.

## Running it

```bash
cd examples/mvp-api-service
cargo run
```

Run it from this directory: `public/` (static files) and `uploads/` (stored files) are
resolved relative to the working directory, so `cargo run -p mvp-api-service` from the
workspace root would serve `/static/*` as 404 and write uploads to the workspace root.

That's it — no environment variables are required. Three routes
(`POST /widgets`, `GET /widgets/:id`, and the cache they share) degrade gracefully
without a database or Redis configured; every other route works regardless. You'll
see this on startup:

```
WARN DATABASE_URL / WIDGETS_DATABASE_URL not set — /widgets routes will respond with
     `failed_precondition` instead of persisting anything; see README.md to enable them
WARN could not reach Redis — using the in-memory cache backend instead (fine for local
     development; not shared across multiple instances of this service)
```

Neither warning stops the service from starting.

### With real infrastructure

```bash
docker compose up -d   # from the workspace root — Postgres + Redis
DATABASE_URL=postgres://shacore:shacore@localhost/shacore_dev \
  REDIS_URL=redis://localhost:6379 \
  cargo run
```

```
INFO connected to Postgres; /widgets routes are fully enabled
INFO connected to Redis for the widget cache
```

(Any reachable Postgres/Redis works, not just the docker-compose ones — these are
just the credentials that already match `docker-compose.yml`'s services.)

## Environment variables

| Variable | Required? | Effect |
| --- | --- | --- |
| `SHACORE_BIND_ADDR` | No (defaults to `0.0.0.0:8080`) | Address the HTTP server binds to |
| `WIDGETS_DATABASE_URL` / `DATABASE_URL` | No | Enables `POST /widgets` and `GET /widgets/:id`'s persistence. Checked in that order; neither set → those two routes respond with `failed_precondition` instead of crashing the whole service. Set but unreachable → the service **fails to start** (see the "why" in `src/main.rs`'s own comments at that exact check). |
| `WIDGETS_REDIS_URL` / `REDIS_URL` | No | Backs the widget cache with real Redis. Neither set, or unreachable → falls back to an in-memory cache automatically (this one never fails startup — see `shacore-cache`'s own docs for why a cache backend swap is safe where a database one isn't). |
| `WIDGETS_REDIS_URL` / `REDIS_URL` | No | (also used by pub/sub) Redis Streams for the event bus; unreachable → in-memory bus. |
| `SHACORE_JWT_SECRET` | No | HS256 secret (**32+ bytes**). Unset → `POST /login` answers `failed_precondition` and `/me` answers 401 (fails closed). Set but too short → startup fails. |
| `DEMO_PASSWORD` | No (defaults to `correct-horse-battery`) | Password for the single demo user `alice`; hashed with Argon2id at startup. |
| `SHACORE_MAX_BODY_BYTES`, `SHACORE_REQUEST_TIMEOUT_SECS`, `SHACORE_CORS_ORIGINS`, `SHACORE_RATE_LIMIT_PER_MINUTE`, `SHACORE_TRUST_PROXY_HOPS`, `SHACORE_HSTS`, `SHACORE_METRICS`, `SHACORE_METRICS_TOKEN` | No | Production hardening — all optional, see [`../../PRODUCTION.md`](../../PRODUCTION.md#environment-variable-reference). |
| `SHACORE_INTROSPECT=1` | No | Set it and run the binary: prints the generated OpenAPI spec as JSON and exits instead of binding a port. Used by `shacore build`. |

## Routes

Try these in order — several build on state the earlier ones create.

### `GET /hello`

```bash
curl localhost:8080/hello
```
```
Hello from shacore!
```

The simplest possible `#[shacore::api]` — proves the route-registration pipeline
works end to end, not just that each piece compiles in isolation.

### `GET /healthz`, `GET /readyz`

Not declared anywhere in `main.rs` — every service gets these two for free from
`shacore-api`'s router. Both `200 OK`, no body. Point your container orchestrator's
liveness/readiness probes at these.

### `GET /error-demo`

```bash
curl -i localhost:8080/error-demo
```
```
HTTP/1.1 404 Not Found
content-type: application/json

{"code":"not_found","details":null,"message":"this route always 404s — it exists to demonstrate ApiError's response shape"}
```

Demonstrates `shacore::api::error::ApiError`'s documented response shape with zero
manual response-building code.

### `GET /whoami`

```bash
curl -H "Accept-Language: en-US" localhost:8080/whoami
```
```
Accept-Language: en-US
```

Typed header extraction via `shacore::api::extract::Header<T>`.

### `POST /login`, `GET /me` — real token authentication

```bash
export SHACORE_JWT_SECRET=0123456789abcdef0123456789abcdef-change-me   # then cargo run

curl -i localhost:8080/me                                  # 401
curl -s -X POST localhost:8080/login -H 'content-type: application/json' \
  -d '{"username":"alice","password":"wrong"}'
```
```
{"code":"unauthenticated","details":null,"message":"invalid username or password"}
```
```bash
TOKEN=$(curl -s -X POST localhost:8080/login -H 'content-type: application/json' \
  -d '{"username":"alice","password":"correct-horse-battery"}' | jq -r .access_token)
curl -H "Authorization: Bearer $TOKEN" localhost:8080/me
curl -H "Authorization: Bearer ${TOKEN}x" localhost:8080/me      # 401: tampered
```
```
Hello, alice! You are authenticated.
```

`/login` verifies the password against an Argon2id hash (`shacore::api::password`) and
returns an HS256 JWT (`shacore::api::jwt`); `authenticate` in `src/main.rs` verifies it
on later requests. Every other route is **unaffected** by whether you send an
`Authorization` header — `/hello`, `/widgets`, etc. keep working with none — see
`crates/shacore-api/tests/auth_does_not_leak.rs` for the regression test of a real bug
where that wasn't true.

### `GET /cookie-demo`

```bash
curl --cookie "session_id=abc123" localhost:8080/cookie-demo
```
```
session_id cookie: abc123
```

Typed cookie extraction via `shacore::api::extract::Cookie<T>` — mirrors `Header<T>`.

### `POST /widgets`, `GET /widgets/:id` — validation, Postgres, and a read-through cache

```bash
curl -X POST localhost:8080/widgets -H "Content-Type: application/json" \
  -d '{"name":"Widget A","quantity":5}'
```
```
{"id":1,"name":"Widget A","quantity":5}
```

```bash
curl localhost:8080/widgets/1
```
```
{"id":1,"name":"Widget A","quantity":5}
```

(Needs a database configured — see [Environment variables](#environment-variables).
Without one, both routes respond `400 Bad Request` with a clear `failed_precondition`
message instead of a confusing 500 or a crash.)

What actually happens on each call:

1. `POST /widgets` validates the body (`garde`; see the invalid-input example below),
   inserts a row into Postgres, and warms the cache with the new widget — so the very
   next `GET /widgets/1` is served straight from Redis, no database round-trip.
2. `GET /widgets/:id` checks the cache first. A hit skips Postgres entirely. A miss
   queries Postgres, backfills the cache, and returns the result. Cache entries expire
   after 5 minutes (`WIDGET_CACHE_TTL` in `src/main.rs`) so a direct database edit
   (bypassing this service) becomes visible again within a demo-friendly window.

Invalid input:

```bash
curl -X POST localhost:8080/widgets -H "Content-Type: application/json" \
  -d '{"name":"","quantity":5}'
```
```
{"code":"invalid_argument","details":{"name":["length is lower than 1"]},"message":"validation failed"}
```

Not found:

```bash
curl -i localhost:8080/widgets/999
```
```
HTTP/1.1 404 Not Found

{"code":"not_found","details":null,"message":"no widget with id 999"}
```

### `GET /events`, `GET /jobs` — pub/sub and scheduled jobs

`POST /widgets` also publishes a `WidgetCreated` event; the `audit-log` subscription (started in
`main`) logs it. A widget named `poison` always fails, to show retry → dead-letter:

```bash
curl -s -X POST localhost:8080/widgets -H 'content-type: application/json' -d '{"name":"poison","quantity":1}'
sleep 8
curl -s localhost:8080/events      # {"dead_letters":[{"attempts":5,"error":"widget N is poisoned",...}],"processed":...}
curl -s localhost:8080/jobs        # [{"name":"widget-count","runs":1,"failures":0,...}]
```

The `widget-count` job runs every 30 s (and once at start) and logs the row count. Run two copies
with `SHACORE_BIND_ADDR=127.0.0.1:8081` against the same Redis and each 30-second tick runs on
exactly one of them (`skipped_not_leader` counts the ticks the other instance won). Without Redis
both the bus and the job claims fall back to in-memory, which is fine for a single instance.

### `POST /upload`, `GET /uploads/*key` — real file persistence

```bash
echo "hello from shacore" > test.txt
curl -F "file=@test.txt" localhost:8080/upload
```
```
{"uploaded":[{"bytes":19,"field":"file","key":"uploads/test.txt"}]}
```

```bash
curl localhost:8080/uploads/test.txt
```
```
hello from shacore
```

Persists to a local `Bucket` rooted at `./uploads` (created automatically if it
doesn't exist) — no cloud credentials needed. Re-uploading under the same filename
overwrites it, matching `Bucket::upload`'s documented semantics. Set
`SHACORE_STORAGE=s3|gcs|azure` (plus `SHACORE_STORAGE_BUCKET` and credentials; see
`.env.example`) and build with `--features cloud` to store uploads in a cloud bucket
instead; nothing else changes. Startup then calls `check_access()`, so a bad credential
fails immediately.

### `GET /stream-demo` — Server-Sent Events

```bash
curl -N localhost:8080/stream-demo
```
```
data: tick 0

data: tick 1

data: tick 2

data: tick 3

data: tick 4

```

Plain axum SSE (`axum::response::sse`) — no shacore-specific wrapper needed.

### `GET /static/*` — static file serving

```bash
curl localhost:8080/static/index.html
```

Serves whatever's in this crate's `public/` directory via `tower-http`'s `ServeDir`.

## Production hardening in action

None of this is written in `main.rs` — the engine applies it. Try it:

```bash
SHACORE_RATE_LIMIT_PER_MINUTE=30 SHACORE_METRICS=1 SHACORE_METRICS_TOKEN=m3trics \
SHACORE_MAX_BODY_BYTES=65536 SHACORE_CORS_ORIGINS=https://app.example.com cargo run

curl -si localhost:8080/hello | head -12          # security headers + x-request-id
for i in $(seq 1 40); do curl -s -o /dev/null -w "%{http_code} " localhost:8080/hello; done
                                                  # 200 ×30, then 429 (Retry-After)
curl -s -H "Authorization: Bearer m3trics" localhost:8080/metrics | grep http_requests_total
```

Schema comes from `migrations/*.sql`, embedded and applied at startup by
`Database::migrate`.

## What this example deliberately doesn't show
- Uploading to real cloud storage (S3/GCS/Azure) — `shacore-storage`'s own `README.md`
  covers that; swapping it in here is a one-line change (see above).
- Running several services together in one workspace — see
  `examples/tier2-hotel-booking`, `examples/tier3-ecommerce-platform`, and
  `GETTING_STARTED.md`'s "Running more than one service" section.

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or
[MIT license](../../LICENSE-MIT) at your option.

## Settings (`config/`)

The service's own settings (`uploads_dir`, `jobs.widget_count_secs`) load through
`shacore::core::appconfig` from `config/default.toml`, `config/<SHACORE_ENV>.toml` and
`APP_*` variables (`APP_UPLOADS_DIR`, `APP_JOBS__WIDGET_COUNT_SECS`). All have defaults, so
the files are optional. A bad value fails startup before any connection is opened.
