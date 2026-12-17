//! TIER 1 EXAMPLE: a todo app as ONE service.
//!
//! Read this file first. It only *starts* the service; the real work is in
//! the modules it lists:
//!
//!   config.rs        settings from config/*.toml
//!   auth.rs          how callers are recognised (#[shacore::auth])
//!   todos/           the "todos" capability: model.rs, store.rs, routes
//!
//! Layout (see SHACORE_APP_STRUCTURE.md, "Tier 1"):
//!
//!   todo-app/
//!   ├── Cargo.toml     one package, one service
//!   ├── config/        non-secret settings per environment
//!   ├── data/seed/     sample data copied on first start
//!   ├── db/, migrations/   dummy PostgreSQL files (for later)
//!   └── src/           main.rs + one folder per capability

mod auth;
mod config;
mod todos;

use shacore::api::axum::Extension;
use shacore::prelude::*;

/// `#[shacore::main]` turns this `async fn` into a normal `main`. It starts
/// shacore's async runtime for you, which is why this app has no `tokio`
/// dependency. `shacore::Result` is the usual "ok or any error" type.
#[shacore::main]
async fn main() -> shacore::Result<()> {
    // 1. Logging. Pretty text in development, JSON in production.
    shacore::core::telemetry::init("todo-app")?;

    // 2. Settings from config/default.toml (+ config/<env>.toml).
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;

    // 3. The service context (reads SHACORE_BIND_ADDR for the address).
    let ctx = Context::from_env("todo-app")?;

    // `shacore build` and `shacore sdk` start the app only to read its API
    // description. This line makes them exit right here, before we need a
    // key or any data.
    shacore::api::engine::introspect_if_requested(&ctx)?;

    // 4. Authentication: read the API key.
    auth::init_from_env()?;

    // 5. Open the data store.
    let store = todos::store::TodoStore::open(&cfg.data_dir)?;
    shacore::core::log::info!(data_dir = %cfg.data_dir, "todo-app starting");

    // 6. Serve. Every `#[shacore::api]` route in the program registers itself,
    // so there is no list of routes here. `Extension(store)` makes the store
    // available to every handler that asks for it.
    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security(),
        move |router| router.layer(Extension(store)),
    )
    .await?;
    Ok(())
}
