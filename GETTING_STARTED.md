# Getting started with shacore

A from-scratch, step-by-step walkthrough: install the CLI, build up a real service
one feature at a time, and run it locally with real infrastructure. Every command
and every `curl` response below was actually run against this exact workspace while
writing this guide — nothing here is "should work."

If you'd rather see the finished result than build it up: `examples/mvp-api-service`
is every feature in this guide, wired up together in one real service, with its own
`README.md`. This guide is how you'd get there one step at a time.

## Before you start: an honest note on today's install path

shacore isn't published to crates.io yet (see the root `README.md`'s Status section).
That changes exactly one thing about this guide: **how your project's `Cargo.toml`
points at the `shacore` crate.** Everything else — the macros, the routes, the
behavior — is identical before and after publishing. Jump to whichever applies to you:

- **Working inside a clone of this repo** (adding a new example/service to this
  monorepo) → [Path A](#path-a-adding-a-service-inside-this-repo). Fully verified,
  works today, no caveats.
- **Starting a brand-new, separate project** that depends on shacore → [Path
  B](#path-b-starting-a-new-project-that-depends-on-shacore). Works today via a git
  dependency; the crates.io form is shown too, for once it's published.
- **Just ran `shacore app create`** and `cargo build` failed → see [the note at the
  end of Path B](#a-note-on-shacore-app-create-today) — the CLI's generated
  `Cargo.toml` currently points at the (not-yet-published) crates.io package by
  design, and needs one line changed until shacore publishes.

The rest of this guide's route-by-route walkthrough applies to either path
identically — only the first `Cargo.toml` differs.

## Prerequisites

- Rust (this workspace pins a toolchain via `rust-toolchain.toml` — `rustup` will
  pick it up automatically once you're inside the repo).
- `curl`, for trying each route as you add it.
- Optional, only needed once you get to the database/cache sections: Postgres and
  Redis, reachable however you like — `docker compose up -d` (this repo's
  `docker-compose.yml` already provisions both with matching credentials), or
  locally-installed `postgres`/`redis-server`, or anything else that speaks the
  wire protocol.

## Installing the CLI

```bash
cargo install --path shacore-cli --force   # from inside a clone of this repo
```

(Once published: `cargo install shacore-cli`.) This gets you `shacore dev`/`run`/
`build`/`app create` — see `CLI_DESIGN.md` for exactly what each one does and, just
as importantly, which Encore-CLI-inspired commands were deliberately left out and
why. Nothing below strictly requires the CLI — `cargo run` always works — but `shacore
run` is what you want once you have more than one service (it runs every service in
the workspace together, each on its own port, logs prefixed per-service).

## Path A: adding a service inside this repo

```bash
mkdir -p examples/my-service/src
```

`examples/my-service/Cargo.toml`:

```toml
[package]
name = "my-service"
version = "0.1.0"
edition = "2021"

[dependencies]
shacore = { path = "../../crates/shacore", features = ["api"] }
```

Add it to the root `Cargo.toml`'s `members` list:

```toml
members = [
    # ...
    "examples/my-service",
]
```

Then skip to [Your first endpoint](#your-first-endpoint) below — `examples/my-service`
is now a real workspace member and everything from here on applies to it directly.

## Path B: starting a new project that depends on shacore

A separate project, outside this repo, needs the dependency to come from somewhere
Cargo can actually fetch. Two options:

**Today, via a git dependency** (works as soon as this repo is pushed to GitHub —
doesn't require crates.io at all):

```toml
[dependencies]
shacore = { git = "https://github.com/shacoredevs/shacore", features = ["api"] }
```

**Once published to crates.io:**

```toml
[dependencies]
shacore = { version = "0.1", features = ["api"] }
```

Either way, the rest of your `Cargo.toml` and all your code is identical — only this
one line changes. `shacore` is the **only** dependency a service needs. It re-exports
what an app normally reaches for: `#[shacore::main]` replaces `#[tokio::main]`,
`#[shacore::model]` replaces the serde/schemars derives, `shacore::Result` replaces
`anyhow::Result`, and `shacore::tokio`, `shacore::serde`, `shacore::serde_json` and
`shacore::anyhow` are there when you need the real crates. Add your own `tokio`,
`serde` or `anyhow` dependency only if you want features shacore does not re-export.
The database/cache/storage/cron sections below also use `shacore-sqldb` /
`shacore-cache` / `shacore-storage` / `shacore-cron` (covered when we get there).

### A note on `shacore app create` today

`shacore app create my-service` scaffolds exactly the crates.io form above into the
new workspace's `Cargo.toml` — by design, since that's the form a published shacore
expects. Until shacore actually publishes, a workspace it creates won't build as-is;
open the generated root `Cargo.toml` and change the `shacore` entry under
`[workspace.dependencies]` to the git form shown above, and `cargo build` will work.
This is a known, temporary limitation of a pre-publish repository, not a bug in your
project.

## Your first endpoint

`src/main.rs`:

```rust
use shacore::prelude::*;

#[shacore::api(method = GET, path = "/hello", public)]
async fn hello() -> &'static str {
    "Hello from shacore!"
}

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("my-service")?;
    let ctx = Context::from_env("my-service")?;
    shacore::api::engine::serve(ctx.clone(), ctx.config().bind_addr).await?;
    Ok(())
}
```

No `.route("/hello", get(hello))` call anywhere — `#[shacore::api]` registers it
at compile time (via `inventory`; see `shacore-macro`'s own docs if you want the
mechanism) and `engine::serve` picks up every registered route automatically.

```bash
cargo run
# in another terminal:
curl localhost:8080/hello
```

```
Hello from shacore!
```

Two things to notice. `#[shacore::main]` is `#[tokio::main]` with shacore's runtime
settings, so you do not depend on tokio yourself. And `public` is a **decision you made
out loud**: see the next section.

`Context::from_env` reads `SHACORE_BIND_ADDR` (defaults to `0.0.0.0:8080`) — see
`shacore-core`'s `Config` docs for the rest of what it reads. You also get two routes
for free: `GET /healthz` and `GET /readyz`, both `200 OK` with no body — point your
container orchestrator's health checks at those.

## Private by default

Every route is **private unless you write `public`**. A forgotten attribute can
therefore never expose an endpoint; it only makes it return `401`.

```rust
#[shacore::api(method = GET, path = "/about", public)]                     // anyone
#[shacore::api(method = GET, path = "/orders")]                            // any signed-in caller
#[shacore::api(method = DELETE, path = "/orders/:id", roles = ["admin"])]  // only these roles
```

| Caller | Private route | `roles = [...]` route |
| --- | --- | --- |
| no valid credentials | `401 unauthenticated` | `401 unauthenticated` |
| signed in, wrong role | allowed | `403 permission_denied` |
| signed in, right role | allowed | allowed |

`public` together with `roles` is a compile error (a public route has no caller to
check). Private routes need a `#[shacore::auth]` function (see *Authentication*): if
your service has any private route and none is registered, the service **panics at
start-up** and names the routes, rather than silently serving everything or nothing.
Roles come from your identity type: implement `shacore::api::auth::Identity`
(`fn roles(&self) -> Vec<String>`). The generated OpenAPI spec marks each route's
security, and lists `x-shacore-roles` and a `403` response for role-restricted ones.

> `status = 201` on a route only changes the documentation. To really send a 201,
> return `(StatusCode::CREATED, Json(value))`.

## Structured errors

```rust
use shacore::api::error::ApiError;

#[shacore::api(method = GET, path = "/widgets/:id", public)]
async fn get_widget_stub(/* ... */) -> Result<&'static str, ApiError> {
    Err(ApiError::not_found("no widget with that id"))
}
```

```bash
curl -i localhost:8080/widgets/1
```

```
HTTP/1.1 404 Not Found
content-type: application/json

{"code":"not_found","details":null,"message":"no widget with that id"}
```

`ApiError` has a shorthand constructor per gRPC-style error code (`not_found`,
`invalid_argument`, `unauthenticated`, `permission_denied`, `failed_precondition`,
`internal`, and more) — see `shacore_api::error`'s docs for the full list and each
one's mapped HTTP status.

## Typed header and path extraction

```rust
shacore::api::header_name!(AcceptLanguage, "Accept-Language");

#[shacore::api(method = GET, path = "/whoami", public)]
async fn whoami(language: shacore::api::extract::Header<AcceptLanguage>) -> String {
    format!("Accept-Language: {}", language.value())
}
```

```bash
curl -H "Accept-Language: en-US" localhost:8080/whoami
```

```
Accept-Language: en-US
```

Path parameters are plain axum — `Path<i32>` (or any `T: FromStr`) against a
`:name` segment in the route string, no shacore-specific wrapper needed:

```rust
use shacore::api::axum::extract::Path;

#[shacore::api(method = GET, path = "/widgets/:id", public)]
async fn get_widget_by_id(Path(id): Path<i32>) -> String {
    format!("widget {id}")
}
```

A wildcard segment (anything containing a literal `/`, like a storage key) uses `*name`
instead of `:name` — see the [storage section](#file-storage) below for a working
example.

## Authentication

Real token auth is two small pieces: **login** (check a password, hand back a signed
token) and an **auth handler** (verify that token on later requests). shacore ships the
security-sensitive parts — `shacore::api::password` (Argon2id hashing) and
`shacore::api::jwt` (HS256 tokens) — so you never hand-roll a comparison.

```rust
use shacore::api::auth::AuthData;
use shacore::api::error::ApiError;
use shacore::api::extract::Header;
use shacore::api::jwt::{bearer_token, JwtConfig};

shacore::api::header_name!(Authorization, "Authorization");

#[derive(Clone)]
struct CurrentUser {
    name: String,
}

// `#[shacore::auth]` handlers are free functions that only receive
// extractors, so the verifier lives in a static set once in `main`.
static JWT: std::sync::OnceLock<JwtConfig> = std::sync::OnceLock::new();

#[shacore::auth]
async fn authenticate(token: Option<Header<Authorization>>) -> Result<CurrentUser, ApiError> {
    let header = token.ok_or_else(|| ApiError::unauthenticated("missing Authorization header"))?;
    let jwt = JWT.get().ok_or_else(|| ApiError::unauthenticated("auth not configured"))?;
    let raw = bearer_token(header.value())
        .ok_or_else(|| ApiError::unauthenticated("expected `Authorization: Bearer <token>`"))?;
    let claims = jwt.verify(raw).map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    Ok(CurrentUser { name: claims.sub })
}

#[shacore::api(method = GET, path = "/me")]
async fn me(AuthData(user): AuthData<CurrentUser>) -> String {
    format!("Hello, {}! You are authenticated.", user.name)
}
```

In `main`, load the secret (`SHACORE_JWT_SECRET`, **at least 32 bytes**, from your secret
manager — never commit it):

```rust
JWT.set(JwtConfig::from_env()?.issuer("my-service")).ok();
```

And the login route — see `login` in `examples/mvp-api-service/src/main.rs` for the
complete, commented version:

```rust
// 1. look the user up and fetch their stored hash (from your database)
// 2. verify in spawn_blocking — Argon2 is deliberately slow and memory-hungry
let ok = shacore::tokio::task::spawn_blocking(move || shacore::api::password::verify(&password, &stored_hash)).await?;
// unknown user? call `password::burn_time(&password)` so timing doesn't reveal who exists
// 3. on success: jwt.issue(&user_id)?  -> return it as `{"access_token": ...}`
// 4. on failure: the SAME 401 whether the user or the password was wrong
```

Store passwords only as the string `password::hash(&plaintext)` returns (a PHC string with
algorithm, cost parameters and a random salt) — never plaintext, never SHA-256.

A `#[shacore::auth]` handler runs on every request, but it never rejects anything by
itself — it only records who the caller is. Which routes *need* a caller is decided
per route (see *Private by default*):

- no `public` (the default) → the generated guard answers `401` without a caller, and
  `403` if `roles = [...]` does not match; this is the only route affected.
- `public` → the route ignores the auth handler entirely. `/hello` from earlier keeps
  working with no `Authorization` header, in the same service as a protected `/me`.
- `AuthData<T>` as a parameter hands the handler the identity; `Option<AuthData<T>>`
  gives `None` instead of rejecting (useful on a `public` route that behaves
  differently for signed-in callers).

```bash
export SHACORE_JWT_SECRET=0123456789abcdef0123456789abcdef-change-me
cargo run   # in the example crate's directory

curl -i localhost:8080/me                                        # 401, no header
TOKEN=$(curl -s -X POST localhost:8080/login -H 'content-type: application/json' \
  -d '{"username":"alice","password":"correct-horse-battery"}' | jq -r .access_token)
curl -H "Authorization: Bearer $TOKEN" localhost:8080/me         # 200
curl -H "Authorization: Bearer ${TOKEN}x" localhost:8080/me      # 401 — tampered
```

```
Hello, alice! You are authenticated.
```

> **Why this is called out so specifically:** an earlier version of this exact macro
> had a real bug where auth failure short-circuited *every* route in the service, not
> just ones using `AuthData<T>` — found and fixed during the work that produced this
> guide. `crates/shacore-api/tests/auth_does_not_leak.rs` is the regression test; if
> you're curious how a macro-generated bug like that gets caught, that file (and the
> comment above its `shacore` dev-dependency in `shacore-api`'s `Cargo.toml`) walks
> through it.

### Cookie sessions need CSRF protection

If browsers authenticate with a **cookie**, a hostile web page can make the visitor's
browser send requests with that cookie attached. Turn on CSRF protection:

```rust
use shacore::api::csrf::CsrfConfig;
use shacore::api::security::SecurityConfig;

let security = SecurityConfig::default()
    .cors_origins(["https://shop.example.com"])
    .csrf(CsrfConfig::new(std::env::var("SHACORE_CSRF_SECRET")?)?   // >= 32 bytes, from your secret store
        .allowed_origins(["https://shop.example.com"]));
shacore::api::engine::serve_with_security(ctx.clone(), addr, security, |r| r).await?;
```

(or set `SHACORE_CSRF_SECRET` and use `serve_with`, which reads the environment).
How it behaves:

1. A safe request (`GET`/`HEAD`/`OPTIONS`) receives a signed token in a cookie
   (`shacore_csrf`) **and** in the `X-CSRF-Token` response header.
2. Your front-end copies that value into an `X-CSRF-Token` request header on every
   `POST`/`PUT`/`PATCH`/`DELETE`.
3. A state-changing request that carries cookies is accepted only if the header matches
   the cookie, the signature is valid, and any `Origin` is allowed; otherwise `403`.
4. Requests using `Authorization: Bearer ...` are exempt (browsers never add that header
   on their own), and so are requests with no cookies at all.

For local plain-http testing only, `SHACORE_CSRF_INSECURE_COOKIE=1` drops the `Secure`
cookie flag. Never set it in production.

Cookies work the same way as headers, via `shacore::api::cookie_name!` and
`shacore::api::extract::Cookie<T>` — see `shacore-api`'s own docs for the full
example.

## Request validation

```rust
use shacore::api::garde::Validate;
use shacore::api::axum::Json;

#[derive(serde::Deserialize, garde::Validate)]
struct CreateWidget {
    #[garde(length(min = 1, max = 50))]
    name: String,
    #[garde(range(min = 1, max = 1000))]
    quantity: u32,
}

#[shacore::api(method = POST, path = "/widgets", public)]
async fn create_widget_stub(Json(payload): Json<CreateWidget>) -> Result<String, ApiError> {
    payload.validate()?;
    Ok(format!("would create {} x{}", payload.name, payload.quantity))
}
```

```bash
curl -X POST localhost:8080/widgets -H "Content-Type: application/json" \
  -d '{"name":"","quantity":5}'
```

```
{"code":"invalid_argument","details":{"name":["length is lower than 1"]},"message":"validation failed"}
```

> One extra `Cargo.toml` line is needed for this one: `#[derive(garde::Validate)]`'s
> generated code references `::garde::...` directly, which needs `garde` as a real
> dependency of *your* crate (not just reachable through `shacore::api::garde`) —
> add `garde = "0.22"`. Full explanation in the root `README.md`'s "One exception"
> section; it's a Rust macro-hygiene requirement, not a design compromise.

## A Postgres-backed resource

Add the dependency:

```toml
shacore-sqldb = { path = "../../crates/shacore-sqldb" }   # Path A
sqlx          = { workspace = true }                       # for query_as / FromRow
```

(Path B, outside this repo: `shacore-sqldb = { git = "https://github.com/shacoredevs/shacore" }`,
or the crates.io form once published — same git/crates.io choice as `shacore` itself.)

```rust
use shacore_sqldb::Database;

#[derive(serde::Serialize, sqlx::FromRow)]
struct Widget {
    id: i32,
    name: String,
    quantity: i32,
}

async fn setup(db: &Database) -> shacore::Result<()> {
    // Versioned migrations: ./migrations/20261209000000_create_widgets.sql etc.,
    // embedded into the binary at compile time and applied in order.
    db.migrate(&sqlx::migrate!("./migrations")).await?;
    Ok(())
}
```

`migrations/20261209000000_create_widgets.sql`:

```sql
CREATE TABLE IF NOT EXISTS widgets (
    id SERIAL PRIMARY KEY, name TEXT NOT NULL, quantity INTEGER NOT NULL
);
```

`migrate` skips what's already applied, serialises concurrent replicas with an advisory
lock, and **refuses to start if you edited a migration that already ran** (sqlx stores a
checksum). To change the schema, add a new, higher-numbered file — never edit an old one.
(`db.migrate_from_dir("migrations")` loads the files at runtime instead of embedding them.)

For production, size the pool deliberately —
`Database::connect_with(url, PoolOptions { max_connections: 10, acquire_timeout: Duration::from_secs(5) })`
— so replicas × `max_connections` stays under Postgres's own limit, and use
`db.ping()` for a readiness check.

`Database::from_env("widgets")` looks for `WIDGETS_DATABASE_URL`, falling back to a
plain `DATABASE_URL` — set one and it connects; set neither and you get a clean
`ShacoreError::Config` you can match on to degrade gracefully (keep the service
running with that one feature disabled) rather than crash. `examples/mvp-api-service`
does exactly that — see its `README.md` and `main.rs` for the full pattern, including
*why* a missing URL degrades gracefully while a URL that's set-but-unreachable is
treated as a hard startup failure (the two really are different situations, and the
example's `main.rs` has the full reasoning inline).

```bash
DATABASE_URL=postgres://shacore:shacore@localhost/shacore_dev cargo run
```

Postgres unavailable? Nothing above breaks — only the routes that touch `Database`
need it.

## A read-through cache

```toml
shacore-cache = { path = "../../crates/shacore-cache" }   # Path A
```

```rust
use shacore_cache::Cache;
use std::time::Duration;

async fn get_cached_widget(cache: &Cache, id: i32, db: &Database) -> Result<Widget, ApiError> {
    let key = format!("widget:{id}");

    if let Ok(Some(bytes)) = cache.get(&key).await {
        if let Ok(widget) = serde_json::from_slice::<Widget>(&bytes) {
            return Ok(widget); // cache hit — no database round-trip
        }
    }

    let widget: Widget = sqlx::query_as("SELECT id, name, quantity FROM widgets WHERE id = $1")
        .bind(id)
        .fetch_optional(db.pool())
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found(format!("no widget with id {id}")))?;

    if let Ok(bytes) = serde_json::to_vec(&widget) {
        let _ = cache.set_with_ttl(&key, bytes, Duration::from_secs(300)).await;
    }
    Ok(widget)
}
```

`Cache::from_env("widgets")` follows the same `{NAME}_REDIS_URL` → `REDIS_URL`
convention as `Database::from_env` — but unlike the database, there's no reason to
degrade a cache miss into "feature disabled": `Cache::in_memory()` is a real,
first-class backend, not a fallback to apologize for, so a reasonable default is to
always fall back to it when Redis isn't reachable rather than disabling caching
entirely:

```rust
let cache = Cache::from_env("widgets").await.unwrap_or_else(|_| Cache::in_memory());
```

## File storage

```toml
shacore-storage = { path = "../../crates/shacore-storage" }   # Path A
```

```rust
use shacore::api::axum::extract::{Extension, Multipart, Path};
use shacore_storage::Bucket;

#[shacore::api(method = POST, path = "/upload", public)]
async fn upload(
    Extension(bucket): Extension<Bucket>,
    mut multipart: Multipart,
) -> Result<String, ApiError> {
    while let Some(field) = multipart.next_field().await.map_err(|e| ApiError::invalid_argument(e.to_string()))? {
        let file_name = field.file_name().unwrap_or("upload").to_string();
        let data = field.bytes().await.map_err(|e| ApiError::invalid_argument(e.to_string()))?;
        bucket.upload(&format!("uploads/{file_name}"), data).await?;  // ShacoreError -> ApiError via `?`
    }
    Ok("uploaded".to_string())
}

// *key (wildcard), not :key — uploaded keys already contain a literal "/"
#[shacore::api(method = GET, path = "/uploads/*key", public)]
async fn download(Extension(bucket): Extension<Bucket>, Path(key): Path<String>) -> Result<Vec<u8>, ApiError> {
    Ok(bucket.download(&format!("uploads/{key}")).await?.to_vec())
}
```

`Bucket::local("uploads")` (auto-creates the directory) works with zero cloud
credentials for local development. For production, point the same `Bucket` at S3,
GCS or Azure with [`Bucket::from_env()`](#cloud-storage-and-credentials); nothing else in
this file changes. `Extension<Bucket>` is how the bucket reaches the handler: register it
with `.layer(Extension(bucket))` on the router — see
[Wiring it all together](#wiring-it-all-together) below for exactly where that goes.

```bash
echo "hello" > test.txt
curl -F "file=@test.txt" localhost:8080/upload
curl localhost:8080/uploads/test.txt
```

```
uploaded
hello
```


### Cloud storage and credentials

S3 (and S3-compatible services such as MinIO or R2), Google Cloud Storage and Azure Blob
sit behind the `shacore-storage` features `s3`, `gcs` and `azure`. Choose the backend and
supply credentials with environment variables (full table in the `shacore_storage::config`
docs, and a commented template in `.env.example`):

```bash
SHACORE_STORAGE=s3
SHACORE_STORAGE_BUCKET=my-bucket
SHACORE_STORAGE_REGION=eu-west-1
# credentials: see below
```

```rust
let bucket = Bucket::from_env()?;   // or Bucket::from_config(&StorageConfig::S3(..))
bucket.check_access().await?;       // fail at startup, not on the first upload
```

**Credentials, in order of preference:**

1. **Ambient** (set nothing). On AWS/GCP/Azure the SDK finds the identity of the running
   pod or VM (IAM roles for service accounts, GKE Workload Identity, Azure managed
   identity). There is no long-lived secret to leak or rotate. Use this in production.
2. **Explicit**: `SHACORE_STORAGE_ACCESS_KEY_ID` + `SHACORE_STORAGE_SECRET_ACCESS_KEY` (S3),
   `SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH` or `..._KEY` (GCS),
   `SHACORE_STORAGE_AZURE_ACCESS_KEY` or `..._SAS_TOKEN` (Azure). For CI, local development
   and platforms without workload identity; inject them from your secret manager.
3. **Anonymous** (`SHACORE_STORAGE_ANONYMOUS=1`) for public buckets.

Protections built in: secrets live in a `Secret` type whose `Debug` prints `[redacted]`;
error messages name the *setting*, never its value, and known secrets are scrubbed from
errors coming back from the cloud; a credential still saying `REPLACE_ME` (or `changeme`,
`<...>`) stops startup with a clear message; and a plain `http://` endpoint is refused
unless you set `SHACORE_STORAGE_ALLOW_HTTP=1`, so credentials don't cross the network in
the clear by accident. `check_access()` needs read permission on the bucket.

In code, with explicit credentials:

```rust
use shacore_storage::{Bucket, S3Config, S3Credentials, Secret, StorageConfig};

let mut cfg = S3Config::new("my-bucket");
cfg.region = Some("eu-west-1".into());
cfg.credentials = S3Credentials::Static {
    access_key_id: std::env::var("MY_KEY_ID")?,
    secret_access_key: Secret::new(std::env::var("MY_SECRET")?),
    session_token: None,
};
let bucket = Bucket::from_config(&StorageConfig::S3(cfg))?;
```

The example service does this automatically when `SHACORE_STORAGE` is set (build it with
`--features cloud`).

## Streaming and static files

Both are plain axum/tower-http, already re-exported through `shacore::api` — no
shacore-specific wrapper:

```rust
use shacore::api::axum::response::sse::{Event, KeepAlive, Sse};
use shacore::api::futures_util::stream::{self, Stream, StreamExt};
use std::convert::Infallible;

#[shacore::api(method = GET, path = "/stream-demo", public)]
async fn stream_demo() -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = stream::iter(0..5).map(|i| Ok(Event::default().data(format!("tick {i}"))));
    Sse::new(stream).keep_alive(KeepAlive::default())
}
```

Static files are wired on at the router level — see the next section. (`ServeDir::new("public")` and `Bucket::local("uploads")` resolve relative to the directory you launch the binary from — run from your service's own directory.)

## Background work: scheduled jobs and events

Two more primitives (both `publish = false` for now, so depend on them by path like
`shacore-cache`): **`shacore-cron`** for work that happens on a clock, and **`shacore-pubsub`**
for work that happens *because something happened*. Both are wired into
`examples/mvp-api-service`.

### Scheduled jobs

```rust
use shacore_cron::{Schedule, Scheduler};

let scheduler = Scheduler::new()
    .exclusive(cache.clone())                       // one replica per tick (needs a shared Redis cache)
    .job("widget-count",
         Schedule::every(Duration::from_secs(30)).run_on_start(),   // or Schedule::cron("30 2 * * *")?
         move || { let db = db.clone(); async move { /* ... */ Ok::<_, String>(()) } });

let stats = scheduler.stats();                      // clone-able counters for a status endpoint
let (stop, stopped) = shacore::tokio::sync::oneshot::channel::<()>();
let task = shacore::tokio::spawn(scheduler.run(async move { let _ = stopped.await; }));
// ... on shutdown:  stop.send(()); task.await;
```

Jobs are wall-clock aligned (`every(5 min)` fires at :00, :05, :10…), never overlap within a
process, survive errors/panics/hangs (`job_timeout`, default 10 min), and drain on shutdown.
Cron expressions are UTC. **Without `.exclusive(..)` a job runs once per replica per tick.** With
it, each tick is claimed by one replica via an atomic Redis `SET NX` — verified with two real
instances. It is *not* a durable queue: missed ticks aren't replayed and nothing retries; for
retried work, publish a message from the job. Details: [`crates/shacore-cron/README.md`](./crates/shacore-cron/README.md).

```bash
curl -s localhost:8080/jobs
# [{"failures":0,"name":"widget-count","runs":1,"running":false,"skipped_not_leader":0,"skipped_overlap":0}]
```

### Events (pub/sub)

```rust
#[derive(Serialize, Deserialize)]
struct WidgetCreated { id: i32, name: String, quantity: i32 }

let bus = PubSub::from_env("widgets").await?;       // Redis Streams; or PubSub::in_memory()
let topic = bus.topic::<WidgetCreated>("widget-created");

// Subscribe at start-up, BEFORE anything publishes:
let audit = topic.subscribe("audit-log", SubscriptionOptions::default(), |ev| async move {
    tracing::info!(id = ev.id, "audit: widget created");
    Ok::<_, String>(())          // Err / panic / timeout => retried with backoff, then dead-lettered
}).await?;

topic.publish(&WidgetCreated { id: 1, name: "gizmo".into(), quantity: 3 }).await?;   // in create_widget
audit.stop().await;                                 // on shutdown
```

Delivery is **at-least-once** — make handlers idempotent. Each distinct subscription name gets
every message; instances sharing a name split the work. A message that keeps failing is retried
(`max_attempts`, exponential backoff), then written to the topic's dead-letter stream and
acknowledged so it can't block the queue. A subscription only sees messages published *after* it
was first created. Try the failure path:

```bash
curl -s -X POST localhost:8080/widgets -H 'content-type: application/json' -d '{"name":"poison","quantity":1}'
sleep 8; curl -s localhost:8080/events
# {"dead_letters":[{"attempts":5,"error":"widget 4 is poisoned","subscription":"audit-log",...}],"processed":1}
```

Limits and the full delivery model: [`crates/shacore-pubsub/README.md`](./crates/shacore-pubsub/README.md).

## API documentation and a typed client SDK

Every `#[shacore::api]` is described in an OpenAPI 3 document built from
the handler's **signature**, with nothing extra to write:

| From the signature | In the spec |
|---|---|
| `Path<u64>` / `Path<(u64, String)>` / `:id` and `*key` in the route | typed path parameters |
| `Query<T>` | one query parameter per field of `T` (required unless `Option`) |
| `Json<T>` argument | JSON request body |
| `Multipart` argument | `multipart/form-data` body |
| `Json<T>`, `Result<Json<T>, ApiError>`, `String`, `()`/`StatusCode` return | the success response |
| `AuthData<_>` / `Option<AuthData<_>>` | bearer auth required / optional (+ `401`) |
| `Result<_, ApiError>` | the `ApiError` JSON body as the error response |
| the handler's `///` doc comment | summary (first paragraph) and description |
| `status = 201` on the attribute | the documented success status |

```rust
use shacore::api::schemars::JsonSchema;

#[derive(serde::Deserialize, garde::Validate, JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct CreateWidget {
    #[garde(length(min = 1, max = 50))]
    #[schemars(length(min = 1, max = 50))] // mirror the rule so clients see it
    name: String,
}
```

Derive `JsonSchema` on request/response types to get field-level schemas under
`components.schemas`. A type without the derive still compiles and appears as a
plain object, so you can adopt it gradually. `garde` rules are not inferred;
repeat the important ones with `#[schemars(...)]`.

**Group endpoints into a service** and they are tagged in the spec (and so in
the SDK): put them in an inline module annotated with
`#[shacore::service(name = "billing")]`. Nested modules inherit the tag.

**Generate the spec and a TypeScript client:**

```bash
shacore build                       # writes openapi.json
shacore sdk --out web/src/api       # writes web/src/api/client.ts
shacore sdk --spec openapi.json     # from an existing spec, no build
```

```ts
import { ShacoreClient, ApiError } from "./api/client";

const api = new ShacoreClient({ baseUrl: "https://api.example.com", token: () => session.token });
const widget = await api.createWidget({ name: "gear", quantity: 3 });
try { await api.getWidget(999); }
catch (e) { if (e instanceof ApiError && e.code === "not_found") { /* ... */ } }
```

The client has no dependencies (it uses `fetch`), one method per operation
(`operationId` = the handler name), and throws `ApiError` with the server's
`code`/`message`/`details`. Handlers whose response shape can't be known
(`impl IntoResponse`, streams) return the raw `Response`.

**Generating without infrastructure:** the spec is printed when the binary starts
with `SHACORE_INTROSPECT=1`, but that normally happens after your `main` has
connected to its database. Call
`shacore::api::engine::introspect_if_requested(&ctx)?` right after creating the
`Context` so `shacore build` works on a machine with no Postgres or Redis (a
CI runner, say).

## Logging and your own configuration

**Logging.** `shacore::core::log` re-exports the `tracing` macros, so you need no
extra dependency. Put context in fields, not in the message:

```rust
use shacore::core::log;

log::info!(order_id, "order placed");
log::warn!(order_id, retries = 3, "payment slow");
log::error!(error = %e, order_id, "payment failed");
```

With `SHACORE_ENV=production` logs are **one JSON object per line** with your fields at
the top level (`{"level":"INFO","message":"order placed","order_id":42,...}`), which is
what log aggregators want; otherwise they are human-readable. Override with
`SHACORE_LOG_FORMAT=json|pretty` (a typo is a startup error, not a silent change).
Verbosity is `RUST_LOG`. Never log secrets or personal data.

Every request also gets **one access-log line** (`target = "shacore::access"`) with
`method`, `route`, `status`, `latency_ms` and `request_id`. `route` is the route
*pattern* (`/widgets/:id`), and the query string, headers, body and client IP are never
logged. 5xx responses log at `error`; `/healthz`, `/readyz` and `/metrics` log at `debug`
so probes don't drown real traffic. Turn it off with `SHACORE_ACCESS_LOG=0`, or quieten it
with `RUST_LOG=info,shacore::access=warn`.

**Your own settings.** Describe them as a `serde` struct and load them once at startup:

```rust
#[derive(serde::Deserialize)]
struct AppConfig {
    #[serde(default = "default_page_size")]
    page_size: u32,
    database_url: String,           // required: startup fails if it's missing
    #[serde(default)]
    jobs: JobsConfig,
}

let cfg: AppConfig = shacore::core::appconfig::load()?;
```

Sources, lowest to highest precedence: `config/default.toml`, then
`config/<SHACORE_ENV>.toml` (`development`, `staging`, `production`), then `APP_*`
environment variables with `__` for nesting (`APP_JOBS__WIDGET_COUNT_SECS=60`).
All files are optional (the container image has none and runs on defaults plus
variables); a malformed file is an error. Use `Loader::new().dir(..).env_prefix(..)` to
change the location or prefix.

Two safety properties worth knowing: error messages name the key and the expected type
but **never the value** (a mistyped secret doesn't land in your logs), and the environment
name is validated before it becomes a file path. Keep secrets out of the TOML files, since
they get committed and baked into images; pass them as environment variables.

## Production hardening (on by default)

You write none of this; `engine::serve`/`serve_with` apply it to every service,
including routes you add in `serve_with`'s closure and `/static`:

| Protection | Default |
| --- | --- |
| Request body limit | 2 MiB → `413` |
| Request timeout | 30 s → JSON `504` |
| Security headers (`nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, restrictive CSP, `Permissions-Policy`) | on |
| Panic containment — a panicking handler returns a generic JSON `500`, never a dropped connection or a leaked message | on |
| Server-error redaction — `internal`/`unknown`/`data_loss` messages are **logged**, the client sees only `"internal server error"` | on |
| `X-Request-Id` on every response (client-supplied value preserved) | on |
| CORS | **off** (same-origin) |
| Rate limiting, `/metrics`, HSTS | **off** (opt in) |

Tune with environment variables — no code change:

```bash
SHACORE_MAX_BODY_BYTES=1048576        # 1 MiB
SHACORE_REQUEST_TIMEOUT_SECS=10       # 0 disables
SHACORE_CORS_ORIGINS=https://app.example.com,https://admin.example.com   # or `*`
SHACORE_RATE_LIMIT_PER_MINUTE=120     # per client IP; SHACORE_RATE_LIMIT_BURST optional
SHACORE_TRUST_PROXY_HOPS=1            # number of reverse proxies in front (see below)
SHACORE_HSTS=1                        # only when served over HTTPS
SHACORE_METRICS=1 SHACORE_METRICS_TOKEN=change-me   # Prometheus at /metrics
```

A typo'd value (`SHACORE_MAX_BODY_BYTES=lots`) or an unsafe combination (`*` origins *with*
credentials) **stops startup** with a clear error instead of silently weakening things.

Or configure in code with `engine::serve_with_security(ctx, addr, SecurityConfig::default()
.max_body_bytes(512 * 1024).cors_origins(["https://app.example.com"]), |router| router)`.

**Behind a load balancer?** Set `SHACORE_TRUST_PROXY_HOPS` to the number of proxies in
front of you; otherwise every request looks like it comes from the proxy and shares one
rate-limit bucket. Leave it at `0` when clients connect directly — the limiter then ignores
`X-Forwarded-For` entirely, so it can't be spoofed.

Try it:

```bash
SHACORE_RATE_LIMIT_PER_MINUTE=30 SHACORE_METRICS=1 cargo run
for i in $(seq 1 40); do curl -s -o /dev/null -w "%{http_code} " localhost:8080/hello; done
# 200 ×30 ... then 429s, with a Retry-After header; /healthz is never throttled
curl -s localhost:8080/metrics | grep http_requests_total
```

See **[`SECURITY.md`](./SECURITY.md)** for the threat model and **[`PRODUCTION.md`](./PRODUCTION.md)**
for the pre-launch checklist.

## Wiring it all together

Shared state (a `Bucket`, a `Database`, a `Cache`) reaches your handlers via
`axum::Extension`, applied on the router through `serve_with`'s `extend` closure —
`shacore-api` doesn't need its own "app state" concept layered on top since
`Extension` already does the job:

```rust
#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("my-service")?;
    let ctx = Context::from_env("my-service")?;

    let bucket = shacore_storage::Bucket::local("uploads")?;

    shacore::api::engine::serve_with(ctx.clone(), ctx.config().bind_addr, |router| {
        router
            .nest_service("/static", shacore::api::tower_http::services::ServeDir::new("public"))
            .layer(shacore::api::axum::extract::Extension(bucket))
    })
    .await?;
    Ok(())
}
```

For the complete, real version of this — every section above, all wired together,
including the database/cache graceful-degradation pattern in full — read
`examples/mvp-api-service/src/main.rs`. It's heavily commented and it's the project's
own integration test, so it's guaranteed to actually compile and run exactly as shown.

## Complete example applications

Three runnable projects under `examples/` follow the three tiers of
[`SHACORE_APP_STRUCTURE.md`](SHACORE_APP_STRUCTURE.md), each with a `README.md`, a
`scripts/smoke.sh` and heavy comments written for beginners:

| Project | Tier | What it shows |
| --- | --- | --- |
| [`examples/tier1-todo-app`](examples/tier1-todo-app) | single service | API-key auth, validation, JSON storage |
| [`examples/tier2-hotel-booking`](examples/tier2-hotel-booking) | one directory per service | JWT roles, a shared crate, `ServiceClient`, atomic bookings |
| [`examples/tier3-ecommerce-platform`](examples/tier3-ecommerce-platform) | grouped services + gateway | cookie *and* bearer auth, CSRF, CORS, rate limits, Redis cache, local object storage, scheduled jobs, internal service tokens |

They are standalone Cargo projects (not part of this repo's workspace); each lists
`shacore` as its only dependency apart from the infrastructure crates.

## Calling another service

Once an application has more than one service, a service reaches a neighbour with a
`ServiceClient`. It is `const`, so it lives in a `static`, and every client shares one
connection pool:

```rust
use shacore::clients::{self, ServiceClient};

static BILLING: ServiceClient = ServiceClient::new("billing");

async fn fetch_invoices() -> Result<String, clients::reqwest::Error> {
    BILLING.get("/invoices").send().await?.error_for_status()?.text().await
}
```

The service name must be a valid service name (lowercase letters, digits, single hyphens);
a bad name in a `static` is a compile error. The address is deployment configuration:
set `SHACORE_SERVICE_BILLING_URL=http://billing:8080` (name upper-cased, `-` becomes `_`)
and call `BILLING.check()` at start-up to fail fast if it is missing or malformed.
Redirects are never followed, a path cannot change the target host, timeouts are bounded
(5 s connect, 30 s total, overridable per request), and a malformed URL is never echoed in an
error. A configuration or path error comes out of `.send()` as a normal `reqwest::Error`.
It does not yet forward the request id or the caller's credentials; add what you need with
`.header(...)` / `.bearer_auth(...)`. How to lay out several services, and which rules
`shacore check` enforces, is in **`SHACORE_APP_STRUCTURE.md`**.

## Running more than one service

```bash
shacore run
```

Builds and runs every binary in the workspace together, each assigned its own port
(`SHACORE_BIND_ADDR`, auto-incrementing from `8080`), with each service's stdout/
stderr prefixed `[service-name]`. `examples/quantum-portfolio-api` alongside
`examples/mvp-api-service` is a two-service workspace (the quantum one is a placeholder that only serves `/healthz`/`/readyz` today) — `PROJECT_STRUCTURES.md`
has a short workspace example, and **`SHACORE_APP_STRUCTURE.md`** is the full guide to laying out
single-service, one-directory-per-service and grouped applications (verify yours with `shacore check`).

## Running with real infrastructure

```bash
docker compose up -d        # Postgres + Redis, matching credentials this guide uses
cargo run                   # or: shacore run
curl localhost:8080/healthz
```

## Shipping it

`CLOUD.md` covers containerizing with the repo's `Dockerfile`, the Kustomize `k8s/`
layout (dev + production overlays), and what's automated today (CI, image builds)
versus manual (cluster deploys, until `shacore-cloud` is real). `CLI_DESIGN.md`
explains the CLI's scope — what it does today and what's deliberately deferred, and
why. `PROJECT_STRUCTURES.md` has the full single-service and microservices-workspace
layouts this guide builds toward.
