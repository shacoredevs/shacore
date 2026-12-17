//! Reference service demonstrating every shacore feature built so far, end
//! to end — this file is the project's single living integration test:
//! if something here stops compiling or stops behaving as documented,
//! something in the framework broke, not just the example.
//!
//! What's demonstrated, roughly in the order it appears below:
//!
//! 1. A plain route (`/hello`) — proves the macro -> `inventory` -> router
//!    pipeline actually resolves and compiles, not just each piece in
//!    isolation.
//! 2. Structured errors (`/error-demo`) via `ApiError`.
//! 3. Typed header extraction (`/whoami`).
//! 4. Authentication: Argon2id password check at `POST /login` issuing a
//!    JWT, verified by `#[shacore::auth]` for `GET /me`.
//! 5. Typed cookie extraction (`/cookie-demo`).
//! 6. Request-body validation (`garde`, part of `POST /widgets`).
//! 7. **Real persistence** (`shacore-sqldb`): `POST /widgets` /
//!    `GET /widgets/:id` against a real Postgres table — gracefully
//!    degraded (not disabled outright) when no database is configured, so
//!    this file still compiles and runs with zero infrastructure for
//!    everything *except* the two widget routes.
//! 8. **Caching** (`shacore-cache`): `GET /widgets/:id` is a read-through
//!    cache in front of Postgres — a cache hit skips the database
//!    entirely; a miss queries Postgres and backfills the cache.
//! 9. **Object storage** (`shacore-storage`): `POST /upload` /
//!    `GET /uploads/:key` round-trip real file bytes through a `Bucket`,
//!    defaulting to the local filesystem so this works with zero cloud
//!    credentials.
//! 10. Production hardening (security headers, body/time limits, CORS, rate
//!     limiting, `/metrics`, panic containment) — applied by the engine
//!     automatically and tuned by `SHACORE_*` env vars; nothing here to write.
//! 11. Server-Sent Events (`/stream-demo`) and static file serving
//!     (`/static`) — both just axum/tower-http features used directly,
//!     no shacore-specific wrapper needed for either.
//!
//! See this crate's `README.md` for the exact `curl` commands to exercise
//! every route, and the workspace-root `GETTING_STARTED.md` for how this
//! file would look if you were building it up one route at a time instead
//! of reading the finished version.
//!
//! Uses `Context::from_env` (reads `SHACORE_BIND_ADDR`) rather than a
//! hardcoded address specifically so `shacore run` can assign this
//! service its own port when running it alongside other services in a
//! workspace — see `CLI_DESIGN.md` at the workspace root.
use shacore::prelude::*;

use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Multipart, Path};
use shacore::api::axum::response::sse::{Event, KeepAlive, Sse};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shacore::api::extract::{Cookie, Header};
use shacore::api::futures_util::stream::{self, Stream, StreamExt};
use shacore::api::garde::Validate;
use shacore_cache::Cache;
use shacore_cron::{Schedule, Scheduler};
use shacore_pubsub::{PubSub, SubscriptionOptions};
use shacore_sqldb::Database;
use shacore_storage::Bucket;
use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A trivial route registered via `#[shacore::api]`. No manual
/// `.route("/hello", ...)` call exists anywhere in this file — the
/// router picks this up automatically at startup via `inventory`.
#[shacore::api(method = GET, path = "/hello", public)]
async fn hello() -> &'static str {
    "Hello from shacore!"
}

/// Demonstrates `shacore::api::error::ApiError` — returns the
/// documented `{"code": "not_found", "message": "...", "details": null}`
/// shape with a 404 status, with zero manual response-building code.
#[shacore::api(method = GET, path = "/error-demo", public)]
async fn error_demo() -> Result<&'static str, ApiError> {
    Err(ApiError::not_found(
        "this route always 404s — it exists to demonstrate ApiError's response shape",
    ))
}

shacore::api::header_name!(AcceptLanguage, "Accept-Language");

/// Demonstrates `shacore::api::extract::Header<T>` — a real, working
/// named-header extractor, not just a compiling-but-untested type.
#[shacore::api(method = GET, path = "/whoami", public)]
async fn whoami(language: Header<AcceptLanguage>) -> String {
    format!("Accept-Language: {}", language.value())
}

shacore::api::header_name!(Authorization, "Authorization");

/// The application's single auth handler. Runs on every request (see
/// `shacore_api::auth`'s docs for why); `/me` below is the only route
/// that actually requires the result, via its own `AuthData<CurrentUser>`
/// parameter.
#[derive(Clone)]
struct CurrentUser {
    name: String,
}

/// The JWT signer/verifier, set once in `main` from `SHACORE_JWT_SECRET`.
/// A `static` because `#[shacore::auth]` handlers are free functions that
/// receive only extractors, not application state. `None` (secret unset)
/// means token auth is not configured: `/login` and `/me` then fail
/// closed (`failed_precondition` / `401`) rather than accepting anything.
static JWT: std::sync::OnceLock<shacore::api::jwt::JwtConfig> = std::sync::OnceLock::new();

#[shacore::auth]
async fn authenticate(token: Option<Header<Authorization>>) -> Result<CurrentUser, ApiError> {
    let Some(header) = token else {
        return Err(ApiError::unauthenticated("missing Authorization header"));
    };
    let Some(jwt) = JWT.get() else {
        return Err(ApiError::unauthenticated(
            "token authentication is not configured",
        ));
    };
    let raw = shacore::api::jwt::bearer_token(header.value())
        .ok_or_else(|| ApiError::unauthenticated("expected `Authorization: Bearer <token>`"))?;
    // Deliberately vague: never tell a caller *why* a token was refused.
    let claims = jwt
        .verify(raw)
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    Ok(CurrentUser { name: claims.sub })
}

/// Body of `POST /login`.
#[derive(serde::Deserialize, garde::Validate, shacore::api::schemars::JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct Login {
    #[garde(length(min = 1, max = 64))]
    #[schemars(length(min = 1, max = 64))]
    username: String,
    #[garde(length(min = 1, max = 1024))]
    #[schemars(length(min = 1, max = 1024))]
    password: String,
}

/// Response of `POST /login`.
#[derive(serde::Serialize, shacore::api::schemars::JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct Token {
    access_token: String,
    token_type: &'static str,
    expires_in: u64,
}

/// `POST /login` — checks a username/password against an Argon2id hash
/// and returns a signed JWT for `GET /me`.
///
/// The single demo user is `alice`; her password comes from
/// `DEMO_PASSWORD` (hashed once at startup, never stored in plaintext).
/// Security properties worth copying into a real login route:
///
/// - the same `401` for "no such user" and "wrong password", and
///   [`password::burn_time`](shacore::api::password::burn_time) on the
///   unknown-user path so response *time* doesn't reveal usernames;
/// - Argon2 runs in `spawn_blocking` so it can't stall the async runtime;
/// - set `SHACORE_RATE_LIMIT_PER_MINUTE` so guessing is throttled.
#[shacore::api(method = POST, path = "/login", public)]
async fn login(
    Extension(state): Extension<AppState>,
    Json(body): Json<Login>,
) -> Result<Json<Token>, ApiError> {
    body.validate()?;
    let jwt = JWT.get().ok_or_else(|| {
        ApiError::failed_precondition(
            "token auth not configured — set SHACORE_JWT_SECRET (32+ bytes) and restart",
        )
    })?;
    let Login { username, password } = body;
    let known = username == "alice";
    let hash = state.demo_password_hash.clone();
    let ok = tokio::task::spawn_blocking(move || {
        if known {
            shacore::api::password::verify(&password, &hash)
        } else {
            shacore::api::password::burn_time(&password);
            false
        }
    })
    .await
    .map_err(|e| ApiError::internal(format!("login task failed: {e}")))?;
    if !ok {
        return Err(ApiError::unauthenticated("invalid username or password"));
    }
    Ok(Json(Token {
        access_token: jwt.issue(&username)?,
        token_type: "Bearer",
        expires_in: 3600,
    }))
}

/// Demonstrates `shacore::api::auth::AuthData<T>` — requires
/// authentication (missing/invalid auth rejects with 401 via
/// `authenticate` above, before this handler ever runs).
#[shacore::api(method = GET, path = "/me")]
async fn me(AuthData(user): AuthData<CurrentUser>) -> String {
    format!("Hello, {}! You are authenticated.", user.name)
}

shacore::api::cookie_name!(SessionId, "session_id");

/// Demonstrates `shacore::api::extract::Cookie<T>` — a real, working
/// named-cookie extractor, mirroring `Header<T>`'s design.
#[shacore::api(method = GET, path = "/cookie-demo", public)]
async fn cookie_demo(session: Cookie<SessionId>) -> String {
    format!("session_id cookie: {}", session.value())
}

// ---------------------------------------------------------------------
// Shared application state
// ---------------------------------------------------------------------

/// Everything the `/widgets*` and `/upload`/`/uploads/*` routes need
/// beyond what a normal axum extractor already gives them. Attached to
/// the router as an `axum::Extension` in `main` below (see `serve_with`'s
/// `extend` closure) — the same mechanism `tower_http::services::ServeDir`
/// uses for `/static`, just applied to application state instead of a
/// whole sub-service.
///
/// `shacore-api` doesn't (yet) have its own typed "app state" concept
/// layered on top of this — `axum::Extension` already does the job, so
/// there's nothing to add until a real gap shows up.
/// The service's own settings, loaded by [`shacore::core::appconfig`] from
/// `config/default.toml`, `config/<SHACORE_ENV>.toml` and `APP_*` variables
/// (e.g. `APP_UPLOADS_DIR`, `APP_JOBS__WIDGET_COUNT_SECS`). Every field has
/// a default, so the service also runs with no config files at all (as in
/// the container image).
#[derive(Debug, serde::Deserialize)]
struct AppConfig {
    /// Where uploads are stored when using the local-disk bucket.
    #[serde(default = "default_uploads_dir")]
    uploads_dir: String,
    #[serde(default)]
    jobs: JobsConfig,
}

#[derive(Debug, serde::Deserialize)]
struct JobsConfig {
    /// How often the `widget-count` job runs.
    #[serde(default = "default_widget_count_secs")]
    widget_count_secs: u64,
}

impl Default for JobsConfig {
    fn default() -> Self {
        Self {
            widget_count_secs: default_widget_count_secs(),
        }
    }
}

fn default_uploads_dir() -> String {
    "uploads".into()
}

fn default_widget_count_secs() -> u64 {
    30
}

#[derive(Clone)]
struct AppState {
    /// `None` when no database is configured (`DATABASE_URL` /
    /// `WIDGETS_DATABASE_URL` unset) — see `main`'s startup logic for
    /// exactly which failure modes become `None` vs. a hard startup
    /// error. The `/widgets*` routes check this and respond with a clear
    /// `ApiError::failed_precondition` instead of panicking when it's
    /// absent, so the rest of this service still runs with zero
    /// infrastructure.
    db: Option<Database>,
    /// Always present — falls back to `Cache::in_memory()` if Redis
    /// isn't reachable, since (unlike a database) "no persistence, just
    /// serve every request fresh" is a legitimate, already-supported
    /// backend for a cache, not a degraded mode to apologize for.
    cache: Cache,
    /// Always present — defaults to a `Bucket::local` rooted at
    /// `./uploads`, created on startup if it doesn't exist. Swap this one
    /// constructor call for an S3/GCS/Azure-backed `object_store` and
    /// nothing else in this file changes; see `shacore-storage`'s own
    /// docs.
    uploads: Bucket,
    /// Argon2id hash of the demo user's password (see `login`).
    demo_password_hash: String,
    /// Message bus (Redis Streams if reachable, else in-memory) — see
    /// `WidgetCreated` and `main`.
    bus: PubSub,
    /// Counter the `audit-log` subscription bumps, shown by `GET /events`.
    events_processed: Arc<AtomicU64>,
    /// Live counters for the scheduled jobs, shown by `GET /jobs`.
    cron: shacore_cron::StatsReader,
}

/// Event published whenever a widget is created. Any number of
/// subscriptions (each with its own name) can react to it independently —
/// here just one, `audit-log`, started in `main`.
#[derive(serde::Serialize, serde::Deserialize)]
struct WidgetCreated {
    id: i32,
    name: String,
    quantity: i32,
}

/// Topic name for [`WidgetCreated`].
const WIDGET_CREATED_TOPIC: &str = "widget-created";

/// A widget as stored in Postgres and as cached — the same shape in both
/// places, serialized with `serde` for the cache and mapped from SQL rows
/// via `sqlx::FromRow` for Postgres.
#[derive(
    Debug,
    Clone,
    serde::Serialize,
    serde::Deserialize,
    sqlx::FromRow,
    shacore::api::schemars::JsonSchema,
)]
#[schemars(crate = "shacore::api::schemars")]
struct Widget {
    id: i32,
    name: String,
    quantity: i32,
}

/// The validated request body for `POST /widgets` — kept separate from
/// `Widget` on purpose: the request shape (no `id` yet — Postgres assigns
/// it) and the stored/response shape (`id` included) are genuinely
/// different types, not the same struct reused for two jobs.
///
/// Demonstrates `shacore::api::garde` — a JSON body validated with
/// `#[derive(garde::Validate)]`, whose failures convert straight into
/// the documented `ApiError` shape via `?`.
#[derive(serde::Deserialize, garde::Validate, shacore::api::schemars::JsonSchema)]
#[schemars(crate = "shacore::api::schemars")]
struct CreateWidget {
    #[garde(length(min = 1, max = 50))]
    #[schemars(length(min = 1, max = 50))]
    name: String,
    #[garde(range(min = 1, max = 1000))]
    #[schemars(range(min = 1, max = 1000))]
    quantity: u32,
}

/// `POST /widgets` — validates the body, inserts a row into Postgres, and
/// primes the cache with the freshly created widget so the very next
/// `GET /widgets/:id` for this id is a cache hit, not a database
/// round-trip.
///
/// # Errors
///
/// - `ApiError::invalid_argument` if `payload` fails validation (via
///   `garde`'s `Report` -> `ApiError` conversion, same as before).
/// - `ApiError::failed_precondition` if no database is configured — see
///   this crate's `README.md` for how to set `DATABASE_URL`.
/// - `ApiError::internal` if the insert itself fails (constraint
///   violation, connection dropped mid-query, etc.).
#[shacore::api(method = POST, path = "/widgets", public)]
async fn create_widget(
    Extension(state): Extension<AppState>,
    Json(payload): Json<CreateWidget>,
) -> Result<Json<Widget>, ApiError> {
    payload.validate()?;

    let Some(db) = &state.db else {
        return Err(ApiError::failed_precondition(
            "no database configured — set DATABASE_URL (or WIDGETS_DATABASE_URL) and restart; \
             see this crate's README.md",
        ));
    };

    let widget: Widget = sqlx::query_as(
        "INSERT INTO widgets (name, quantity) VALUES ($1, $2) RETURNING id, name, quantity",
    )
    .bind(&payload.name)
    .bind(payload.quantity as i32)
    .fetch_one(db.pool())
    .await
    .map_err(|e| ApiError::internal(format!("failed to insert widget: {e}")))?;

    // Best-effort cache warm: a cache failure here shouldn't fail the
    // request that just successfully persisted the real data — the
    // widget is safely in Postgres either way, and the next read will
    // just be a (slower, but correct) cache miss.
    if let Ok(bytes) = serde_json::to_vec(&widget) {
        if let Err(e) = state
            .cache
            .set_with_ttl(&cache_key(widget.id), bytes, WIDGET_CACHE_TTL)
            .await
        {
            tracing::warn!(widget_id = widget.id, error = %e, "failed to warm widget cache after insert");
        }
    }

    // Announce it. Publishing is best-effort for the same reason as the
    // cache warm above: the widget is already safely in Postgres, and a
    // bus hiccup must not turn a successful create into a 500.
    let event = WidgetCreated {
        id: widget.id,
        name: widget.name.clone(),
        quantity: widget.quantity,
    };
    if let Err(e) = state
        .bus
        .topic::<WidgetCreated>(WIDGET_CREATED_TOPIC)
        .publish(&event)
        .await
    {
        tracing::warn!(widget_id = widget.id, error = %e, "failed to publish widget-created event");
    }

    Ok(Json(widget))
}

/// `GET /events` — what the pub/sub subscription has done so far, plus any
/// dead-lettered messages. Try: create a widget named `poison` and watch
/// it be retried, then appear under `dead_letters` after a few seconds.
#[shacore::api(method = GET, path = "/events", public)]
async fn events(
    Extension(state): Extension<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let dead = state.bus.dead_letters(WIDGET_CREATED_TOPIC, 20).await?;
    Ok(Json(serde_json::json!({
        "processed": state.events_processed.load(Ordering::Relaxed),
        "dead_letters": dead.iter().map(|d| serde_json::json!({
            "subscription": d.subscription,
            "payload": d.payload,
            "error": d.error,
            "attempts": d.attempts,
        })).collect::<Vec<_>>(),
    })))
}

/// `GET /jobs` — live counters for every scheduled job on this instance.
#[shacore::api(method = GET, path = "/jobs", public)]
async fn jobs(Extension(state): Extension<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::Value::Array(
        state
            .cron
            .snapshot()
            .into_iter()
            .map(|j| {
                serde_json::json!({
                    "name": j.name,
                    "runs": j.runs,
                    "failures": j.failures,
                    "skipped_overlap": j.skipped_overlap,
                    "skipped_not_leader": j.skipped_not_leader,
                    "running": j.running,
                })
            })
            .collect(),
    ))
}

/// `GET /widgets/:id` — a read-through cache: check [`Cache`] first, and
/// only fall back to Postgres (then backfill the cache) on a miss.
///
/// # Errors
///
/// - `ApiError::failed_precondition` if no database is configured (same
///   condition as [`create_widget`] — there's nothing to fall back to on
///   a cache miss without one).
/// - `ApiError::not_found` if `id` doesn't exist.
/// - `ApiError::internal` if the query itself fails.
#[shacore::api(method = GET, path = "/widgets/:id", public)]
async fn get_widget(
    Extension(state): Extension<AppState>,
    Path(id): Path<i32>,
) -> Result<Json<Widget>, ApiError> {
    let key = cache_key(id);

    // Cache lookup failures are logged, not propagated as request
    // errors — a broken cache should degrade to "every request hits
    // Postgres", not take the whole route down with it.
    match state.cache.get(&key).await {
        Ok(Some(bytes)) => {
            if let Ok(widget) = serde_json::from_slice::<Widget>(&bytes) {
                tracing::debug!(widget_id = id, "cache hit");
                return Ok(Json(widget));
            }
        }
        Ok(None) => tracing::debug!(widget_id = id, "cache miss"),
        Err(e) => {
            tracing::warn!(widget_id = id, error = %e, "cache lookup failed, falling back to the database")
        }
    }

    let Some(db) = &state.db else {
        return Err(ApiError::failed_precondition(
            "no database configured — set DATABASE_URL (or WIDGETS_DATABASE_URL) and restart; \
             see this crate's README.md",
        ));
    };

    let widget: Widget = sqlx::query_as("SELECT id, name, quantity FROM widgets WHERE id = $1")
        .bind(id)
        .fetch_optional(db.pool())
        .await
        .map_err(|e| ApiError::internal(format!("widget lookup failed: {e}")))?
        .ok_or_else(|| ApiError::not_found(format!("no widget with id {id}")))?;

    if let Ok(bytes) = serde_json::to_vec(&widget) {
        if let Err(e) = state
            .cache
            .set_with_ttl(&key, bytes, WIDGET_CACHE_TTL)
            .await
        {
            tracing::warn!(widget_id = id, error = %e, "failed to backfill widget cache after a miss");
        }
    }

    Ok(Json(widget))
}

/// How long a cached widget is trusted before the next read falls back to
/// Postgres and re-verifies it — short enough that a direct SQL edit
/// (bypassing this service) becomes visible within a demo-friendly amount
/// of time, long enough to still clearly demonstrate a cache hit avoiding
/// a database round-trip.
const WIDGET_CACHE_TTL: Duration = Duration::from_secs(300);

/// The cache key a given widget id is stored under — pulled out so
/// [`create_widget`] and [`get_widget`] can't drift apart on the format.
fn cache_key(id: i32) -> String {
    format!("widget:{id}")
}

/// `POST /upload` — persists every field of a multipart body into the
/// configured [`Bucket`] under `uploads/<field-name-or-filename>`,
/// **overwriting** anything already stored under that key (matching
/// `Bucket::upload`'s own documented semantics) — returns the key(s) to
/// use with [`download_upload`].
#[shacore::api(method = POST, path = "/upload", public)]
async fn upload(
    Extension(state): Extension<AppState>,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut uploaded = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::invalid_argument(e.to_string()))?
    {
        let field_name = field.name().unwrap_or("file").to_string();
        // Prefer the browser/client-supplied filename when present (a
        // real upload form usually has one); fall back to the field name
        // for a plain `curl -F field=@file` where it might be absent.
        let file_name = field
            .file_name()
            .map(str::to_string)
            .unwrap_or_else(|| field_name.clone());
        let data = field
            .bytes()
            .await
            .map_err(|e| ApiError::invalid_argument(e.to_string()))?;
        let key = format!("uploads/{}", sanitize_filename(&file_name));
        let len = data.len();

        // `ShacoreError` (what `Bucket::upload` returns on failure)
        // converts into `ApiError` via `?` directly — see
        // `shacore_api::error`'s `From<ShacoreError>` impl — no
        // `.map_err` needed here, unlike the multipart errors above
        // (which are axum's own error type, not `ShacoreError`).
        state.uploads.upload(&key, data).await?;

        uploaded.push(serde_json::json!({
            "field": field_name,
            "key": key,
            "bytes": len,
        }));
    }

    Ok(Json(serde_json::json!({ "uploaded": uploaded })))
}

/// Reduce a client-supplied filename to a safe storage name: keep only the
/// last path component and a conservative character set. The `Bucket`
/// already refuses to escape its root (there is a regression test for
/// `../` keys), but a filename is untrusted input, so normalise it anyway
/// — defence in depth, and it keeps odd characters out of your keys.
fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').to_string();
    if cleaned.is_empty() {
        "upload".to_string()
    } else {
        cleaned.chars().take(100).collect()
    }
}

/// `GET /uploads/*key` — downloads back whatever [`upload`] stored.
/// `*key` (an axum wildcard segment) rather than `:key` because uploaded
/// keys already contain a literal `/` (the `uploads/` prefix) — a `:key`
/// single-segment param would stop matching at the first `/`.
///
/// Returns raw bytes with no particular `Content-Type` (axum defaults to
/// `application/octet-stream` for a bare `Vec<u8>` response) — good
/// enough for this demo; a real file-serving endpoint would also want to
/// set `Content-Type` from stored metadata, which is a real, separate
/// feature this crate doesn't have yet (object_store does carry
/// per-object metadata; nothing here reads it back out).
#[shacore::api(method = GET, path = "/uploads/*key", public)]
async fn download_upload(
    Extension(state): Extension<AppState>,
    Path(key): Path<String>,
) -> Result<
    (
        [(shacore::api::axum::http::HeaderName, &'static str); 1],
        Vec<u8>,
    ),
    ApiError,
> {
    let full_key = format!("uploads/{key}");
    // A missing object is the caller's mistake (404), not a server fault.
    if !state.uploads.exists(&full_key).await? {
        return Err(ApiError::not_found(format!("no upload named `{key}`")));
    }
    let bytes = state.uploads.download(&full_key).await?;
    // `attachment` makes browsers save user-uploaded content instead of
    // rendering it — an uploaded `.html` file must never run as a page on
    // your origin (stored XSS). Combined with the default
    // `X-Content-Type-Options: nosniff` header.
    Ok((
        [(
            shacore::api::axum::http::header::CONTENT_DISPOSITION,
            "attachment",
        )],
        bytes.to_vec(),
    ))
}

#[cfg(test)]
mod tests {
    use super::sanitize_filename;

    #[test]
    fn filenames_are_reduced_to_a_safe_basename() {
        assert_eq!(sanitize_filename("test.txt"), "test.txt");
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("C:\\Users\\x\\evil.exe"), "evil.exe");
        assert_eq!(sanitize_filename("a b&c.txt"), "a_b_c.txt");
        assert_eq!(sanitize_filename(".."), "upload");
        assert_eq!(sanitize_filename(""), "upload");
        assert_eq!(sanitize_filename("...hidden"), "hidden");
        assert!(sanitize_filename(&"x".repeat(500)).len() <= 100);
    }
}

/// Demonstrates Server-Sent Events via `axum::response::sse` — already
/// fully part of axum itself (see `shacore::api::axum::response::sse`),
/// no shacore-side extractor/wrapper needed. `Sse`/`Event`/`KeepAlive`
/// come straight from axum; `futures_util` (re-exported through the
/// facade) is only here to build the `Stream` axum's `Sse` wraps.
#[shacore::api(method = GET, path = "/stream-demo", public)]
async fn stream_demo() -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = stream::iter(0..5).map(|i| Ok(Event::default().data(format!("tick {i}"))));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    shacore::core::telemetry::init("mvp-api-service")?;

    // Load and validate the service's own settings first: a bad value
    // should fail startup immediately, before any connection is opened.
    let app_cfg: AppConfig = shacore::core::appconfig::load()?;
    shacore::core::log::info!(
        uploads_dir = %app_cfg.uploads_dir,
        widget_count_secs = app_cfg.jobs.widget_count_secs,
        "application config loaded"
    );
    let ctx = Context::from_env("mvp-api-service")?;
    // Lets `shacore build` / `shacore sdk` generate the spec without a
    // database or Redis: prints the OpenAPI JSON and exits when introspecting.
    shacore::api::engine::introspect_if_requested(&ctx)?;

    // --- Database: optional, gracefully degraded ------------------------
    //
    // `Database::from_env` fails two different ways, and this service
    // treats them differently on purpose:
    //
    // - `ShacoreError::Config` (neither `WIDGETS_DATABASE_URL` nor
    //   `DATABASE_URL` is set at all) means "the operator hasn't wired up
    //   a database for this service yet" — a normal, expected state for
    //   local development without `docker compose up`. The service still
    //   starts; only `/widgets*` degrade (see `create_widget`/`get_widget`
    //   above).
    // - `ShacoreError::Infra` (a URL *is* set, but connecting failed) means
    //   the operator clearly intended to use a database and something's
    //   actually broken (wrong credentials, Postgres not up, network
    //   issue) — that's worth failing startup loudly over, not silently
    //   downgrading into "pretend there's no database."
    let db = match Database::from_env("widgets").await {
        Ok(db) => {
            // Versioned migrations: `./migrations/*.sql` is embedded in
            // the binary at compile time and applied in order. Already-
            // applied files are skipped; an edited one is refused.
            db.migrate(&sqlx::migrate!("./migrations")).await?;
            tracing::info!("connected to Postgres; /widgets routes are fully enabled");
            Some(db)
        }
        Err(shacore::core::error::ShacoreError::Config(_)) => {
            tracing::warn!(
                "DATABASE_URL / WIDGETS_DATABASE_URL not set — /widgets routes will respond with \
                 `failed_precondition` instead of persisting anything; see README.md to enable them"
            );
            None
        }
        Err(e) => return Err(e.into()),
    };

    // --- Cache: always present, backend chosen by what's reachable -----
    let cache = match Cache::from_env("widgets").await {
        Ok(cache) => {
            tracing::info!("connected to Redis for the widget cache");
            cache
        }
        Err(e) => {
            tracing::warn!(
                error = %e,
                "could not reach Redis — using the in-memory cache backend instead \
                 (fine for local development; not shared across multiple instances of this service)"
            );
            Cache::in_memory()
        }
    };

    // --- Object storage: local disk by default --------------------------
    //
    // `Bucket::local` creates `./uploads` if it doesn't already exist.
    // Swap for an S3/GCS/Azure-backed `object_store::ObjectStore` (via
    // `Bucket::new`) to point this at real cloud storage — nothing else
    // in this file changes.
    // Local disk by default. Set `SHACORE_STORAGE=s3|gcs|azure` (and build
    // with `--features cloud`) to store uploads in a cloud bucket; the
    // credentials come from the environment, never from code. `check_access`
    // makes a bad credential or bucket name fail HERE, not on the first upload.
    let uploads = if std::env::var_os("SHACORE_STORAGE").is_some() {
        let bucket = Bucket::from_env()?;
        bucket.check_access().await?;
        shacore::core::log::info!("cloud storage configured and reachable");
        bucket
    } else {
        Bucket::local(&app_cfg.uploads_dir)?
    };

    // --- Token auth -----------------------------------------------------
    //
    // Optional like the database: unset secret => /login and /me fail
    // closed. A *set but too short* secret is a hard startup error
    // (`from_env` -> Config), never a silent downgrade.
    if std::env::var_os("SHACORE_JWT_SECRET").is_some() {
        let jwt = shacore::api::jwt::JwtConfig::from_env()?.issuer("mvp-api-service");
        let _ = JWT.set(jwt);
        tracing::info!("JWT auth enabled");
    } else {
        tracing::warn!("SHACORE_JWT_SECRET not set — /login and /me are disabled");
    }
    let demo_password =
        std::env::var("DEMO_PASSWORD").unwrap_or_else(|_| "correct-horse-battery".into());
    let demo_password_hash =
        tokio::task::spawn_blocking(move || shacore::api::password::hash(&demo_password)).await??;

    // --- Message bus: Redis Streams if reachable, else in-memory ---------
    //
    // Like the cache, an in-memory bus is a legitimate local-development
    // backend (nothing is durable or shared across instances, but the
    // handlers behave identically), so an unreachable Redis degrades
    // rather than failing startup.
    let bus = match PubSub::from_env("widgets").await {
        Ok(bus) => {
            tracing::info!("connected to Redis for pub/sub (Redis Streams)");
            bus
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not reach Redis — using the in-memory message bus");
            PubSub::in_memory()
        }
    };

    // Subscribe at start-up, BEFORE anything can publish: a subscription
    // only sees messages published after it was first created.
    let events_processed = Arc::new(AtomicU64::new(0));
    let counter = events_processed.clone();
    let audit_log = bus
        .topic::<WidgetCreated>(WIDGET_CREATED_TOPIC)
        .subscribe("audit-log", SubscriptionOptions::default(), move |ev| {
            let counter = counter.clone();
            async move {
                // Demo of the failure path: this message is retried with
                // backoff and finally dead-lettered (see `GET /events`).
                if ev.name == "poison" {
                    return Err(format!("widget {} is poisoned", ev.id));
                }
                tracing::info!(widget_id = ev.id, name = %ev.name, quantity = ev.quantity, "audit: widget created");
                counter.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        })
        .await?;

    // --- Scheduled jobs ---------------------------------------------------
    //
    // `.exclusive(cache)`: with several replicas sharing Redis, each tick
    // runs on exactly one of them. (With the in-memory cache fallback it
    // only coordinates inside this process, which is fine for one replica.)
    let job_db = db.clone();
    let scheduler = Scheduler::new().exclusive(cache.clone()).job(
        "widget-count",
        // On the wall clock; try Schedule::cron("*/1 * * * *") instead.
        Schedule::every(Duration::from_secs(app_cfg.jobs.widget_count_secs)).run_on_start(),
        move || {
            let db = job_db.clone();
            async move {
                let Some(db) = db else { return Ok(()) };
                let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM widgets")
                    .fetch_one(db.pool())
                    .await
                    .map_err(|e| e.to_string())?;
                tracing::info!(widgets = n, "scheduled job: widget count");
                Ok::<_, String>(())
            }
        },
    );
    let cron_stats = scheduler.stats();
    let (stop_cron, cron_stopped) = tokio::sync::oneshot::channel::<()>();
    let cron_task = tokio::spawn(scheduler.run(async move {
        let _ = cron_stopped.await;
    }));

    let state = AppState {
        db,
        cache,
        uploads,
        demo_password_hash,
        bus,
        events_processed,
        cron: cron_stats,
    };

    // `serve_with` (rather than plain `serve`) lets us add the static
    // file service AND this service's own `AppState` onto the
    // auto-registered router before it starts — see
    // `shacore_api::engine::serve_with`'s own docs for why that seam
    // exists at all. Try it: `curl localhost:8080/static/` after
    // `cargo run`.
    shacore::api::engine::serve_with(ctx.clone(), ctx.config().bind_addr, |router| {
        router
            .nest_service(
                "/static",
                shacore::api::tower_http::services::ServeDir::new("public"),
            )
            .layer(Extension(state))
    })
    .await?;

    // Orderly shutdown: stop taking new work, let in-flight work finish.
    audit_log.stop().await;
    let _ = stop_cron.send(());
    let _ = cron_task.await;
    Ok(())
}
