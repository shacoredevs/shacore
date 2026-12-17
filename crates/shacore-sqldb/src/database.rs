//! [`Database`](crate::database::Database): a Postgres connection handle
//! with environment-driven configuration.

use shacore_core::error::ShacoreError;
use sqlx::PgPool;

/// A connection handle to a Postgres database.
///
/// Cheaply cloneable — wraps [`sqlx::PgPool`], which is itself a
/// connection pool behind an `Arc`.
#[derive(Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// Connect using a database URL read from the environment.
    ///
    /// Looks for `{NAME}_DATABASE_URL` first (`NAME` uppercased — e.g.
    /// `Database::from_env("orders")` looks for `ORDERS_DATABASE_URL`),
    /// falling back to a plain `DATABASE_URL` if that's not set. The
    /// named form lets one service hold connections to more than one
    /// database without them colliding on the same environment variable.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Config`] if neither environment variable
    /// is set, or [`ShacoreError::Infra`] if the URL is set but the
    /// connection itself fails (wrong credentials, unreachable host,
    /// etc.).
    pub async fn from_env(name: &str) -> Result<Self, ShacoreError> {
        let env_key = format!("{}_DATABASE_URL", name.to_uppercase());
        let url = resolve_url(
            &env_key,
            std::env::var(&env_key).ok(),
            std::env::var("DATABASE_URL").ok(),
        )?;
        Self::connect(&url).await
    }

    /// Connect directly with a Postgres connection URL
    /// (`postgres://user:pass@host/dbname`).
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the connection fails.
    pub async fn connect(url: &str) -> Result<Self, ShacoreError> {
        let pool = PgPool::connect(url)
            .await
            .map_err(|e| ShacoreError::Infra(format!("failed to connect to database: {e}")))?;
        Ok(Self { pool })
    }

    /// Connect with explicit pool sizing and timeouts — use this in
    /// production instead of [`connect`](Self::connect)'s defaults when you
    /// need to keep total connections across replicas under the
    /// database's `max_connections`.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the connection fails.
    pub async fn connect_with(url: &str, opts: PoolOptions) -> Result<Self, ShacoreError> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(opts.max_connections)
            .acquire_timeout(opts.acquire_timeout)
            .connect(url)
            .await
            .map_err(|e| ShacoreError::Infra(format!("failed to connect to database: {e}")))?;
        Ok(Self { pool })
    }

    /// Apply every pending migration from `migrator`, in order, inside
    /// sqlx's own bookkeeping (the `_sqlx_migrations` table). Already
    /// applied migrations are skipped, and a migration whose file was
    /// edited after being applied is **refused** (checksum mismatch)
    /// rather than silently ignored. Safe to call on every startup;
    /// concurrent replicas are serialised by an advisory lock.
    ///
    /// Embed your `migrations/` directory at compile time with
    /// `sqlx::migrate!()` so the binary carries its own schema:
    ///
    /// ```ignore
    /// db.migrate(&shacore_sqldb::sqlx::migrate!("./migrations")).await?;
    /// ```
    ///
    /// Files are named `<version>_<description>.sql`, e.g.
    /// `20261209120000_create_widgets.sql`.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if a migration fails to apply or
    /// fails the checksum check.
    pub async fn migrate(&self, migrator: &sqlx::migrate::Migrator) -> Result<(), ShacoreError> {
        migrator
            .run(&self.pool)
            .await
            .map_err(|e| ShacoreError::Infra(format!("migration failed: {e}")))
    }

    /// Like [`migrate`](Self::migrate) but loads `*.sql` files from a
    /// directory **at runtime** (e.g. a path baked into a container
    /// image) instead of embedding them.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] if the directory can't be read,
    /// [`ShacoreError::Infra`] if a migration fails.
    pub async fn migrate_from_dir(
        &self,
        dir: impl AsRef<std::path::Path>,
    ) -> Result<(), ShacoreError> {
        let migrator = sqlx::migrate::Migrator::new(dir.as_ref())
            .await
            .map_err(|e| ShacoreError::Config(format!("cannot load migrations: {e}")))?;
        self.migrate(&migrator).await
    }

    /// Cheap liveness check (`SELECT 1`) for readiness probes.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the database can't be reached.
    pub async fn ping(&self) -> Result<(), ShacoreError> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(|e| ShacoreError::Infra(format!("database ping failed: {e}")))
    }

    /// The underlying `sqlx::PgPool`, for running queries directly with
    /// `sqlx`'s own query-building API (`sqlx::query!`,
    /// `sqlx::query_as`, etc. — re-exported at this crate's root).
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

/// Pool sizing for [`Database::connect_with`].
#[derive(Debug, Clone, Copy)]
pub struct PoolOptions {
    /// Maximum open connections (sqlx default: 10).
    pub max_connections: u32,
    /// How long a request waits for a free connection before failing
    /// (sqlx default: 30 s — often too long for an API with a timeout).
    pub acquire_timeout: std::time::Duration,
}

impl Default for PoolOptions {
    fn default() -> Self {
        Self {
            max_connections: 10,
            acquire_timeout: std::time::Duration::from_secs(5),
        }
    }
}

/// The actual env-var resolution logic behind [`Database::from_env`],
/// taking plain `Option<String>` inputs rather than reading the
/// environment directly — same reasoning as
/// `shacore_core::config::Config`'s equivalent split: deterministic
/// tests for every branch, no real environment mutation, no real
/// connection needed.
fn resolve_url(
    env_key: &str,
    named_url: Option<String>,
    generic_url: Option<String>,
) -> Result<String, ShacoreError> {
    named_url.or(generic_url).ok_or_else(|| {
        ShacoreError::Config(format!(
            "no database URL found: set {env_key} or DATABASE_URL"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_named_url_over_generic() {
        let url = resolve_url(
            "ORDERS_DATABASE_URL",
            Some("postgres://named".to_string()),
            Some("postgres://generic".to_string()),
        )
        .unwrap();
        assert_eq!(url, "postgres://named");
    }

    #[test]
    fn falls_back_to_generic_url_when_named_is_unset() {
        let url = resolve_url(
            "ORDERS_DATABASE_URL",
            None,
            Some("postgres://generic".to_string()),
        )
        .unwrap();
        assert_eq!(url, "postgres://generic");
    }

    #[test]
    fn errors_clearly_when_neither_is_set() {
        let err = resolve_url("ORDERS_DATABASE_URL", None, None).unwrap_err();
        match err {
            ShacoreError::Config(msg) => {
                assert!(msg.contains("ORDERS_DATABASE_URL"));
                assert!(msg.contains("DATABASE_URL"));
            }
            other => panic!("expected ShacoreError::Config, got {other:?}"),
        }
    }

    /// Requires a real Postgres instance — not run by default. To run:
    ///
    /// ```text
    /// docker run -d -p 5432:5432 -e POSTGRES_PASSWORD=postgres postgres:16
    /// DATABASE_URL=postgres://postgres:postgres@localhost/postgres \
    ///     cargo test -p shacore-sqldb -- --ignored
    /// ```
    ///
    /// (The workspace root `docker-compose.yml` already brings up a
    /// Postgres container on port 5432 — credentials `shacore`/`shacore`,
    /// database `shacore_dev` — if you'd rather use `shacore dev` than
    /// the bare `docker run` above; in that case use
    /// `DATABASE_URL=postgres://shacore:shacore@localhost/shacore_dev`.)
    #[tokio::test]
    #[ignore = "requires a real Postgres instance; see this test's own doc comment"]
    async fn connects_and_runs_a_query_against_real_postgres() {
        let db = Database::from_env("test")
            .await
            .expect("failed to connect — is DATABASE_URL set and Postgres reachable?");

        let row: (i32,) = sqlx::query_as("SELECT 1")
            .fetch_one(db.pool())
            .await
            .expect("query failed");
        assert_eq!(row.0, 1);
    }

    /// Migration runner against real Postgres: applies, is idempotent,
    /// and refuses an edited, already-applied migration.
    ///
    /// ```text
    /// DATABASE_URL=postgres://shacore:shacore@localhost/shacore_dev \
    ///     cargo test -p shacore-sqldb -- --ignored
    /// ```
    #[tokio::test]
    #[ignore = "requires a real Postgres instance; see this test's own doc comment"]
    async fn migrations_apply_idempotently_and_detect_tampering() {
        let db = Database::from_env("test")
            .await
            .expect("DATABASE_URL must be set");
        // Unique table + isolated bookkeeping so reruns and other tests don't collide.
        let table = format!("mig_test_{}", std::process::id());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("20260101000000_create.sql");
        std::fs::write(&file, format!("CREATE TABLE {table} (id INT PRIMARY KEY);")).unwrap();

        let schema = format!("mig_schema_{}", std::process::id());
        sqlx::query(&format!("CREATE SCHEMA IF NOT EXISTS {schema}"))
            .execute(db.pool())
            .await
            .unwrap();
        let url = std::env::var("DATABASE_URL").unwrap();
        let scoped = Database::connect_with(
            &format!(
                "{url}{}options=-csearch_path%3D{schema}",
                if url.contains('?') { "&" } else { "?" }
            ),
            PoolOptions {
                max_connections: 1,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        scoped
            .migrate_from_dir(dir.path())
            .await
            .expect("first run applies");
        scoped
            .migrate_from_dir(dir.path())
            .await
            .expect("second run is a no-op");
        sqlx::query(&format!("INSERT INTO {table} (id) VALUES (1)"))
            .execute(scoped.pool())
            .await
            .unwrap();

        std::fs::write(
            &file,
            format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY);"),
        )
        .unwrap();
        let err = scoped.migrate_from_dir(dir.path()).await.unwrap_err();
        assert!(
            matches!(err, ShacoreError::Infra(_)),
            "edited migration must be refused: {err:?}"
        );

        scoped.ping().await.unwrap();
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(db.pool())
            .await
            .unwrap();
    }
}
