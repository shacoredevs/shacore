//! The `rooms` service. This file only STARTS the service.
//!
//!   config.rs        settings from config/*.toml
//!   auth.rs          how callers are recognised
//!   models.rs        the Room data shapes + validation
//!   routes/          browse.rs (public), manage.rs (staff only)

mod auth;
mod config;
mod models;
mod routes;

use hotel_common::store::JsonStore;
use shacore::api::axum::Extension;
use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("rooms")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("rooms")?;
    // Lets `shacore build` / `shacore sdk` read the API description and exit.
    shacore::api::engine::introspect_if_requested(&ctx)?;

    hotel_common::auth::init_jwt_from_env()?; // reads SHACORE_JWT_SECRET
    let rooms: JsonStore<models::Room> = JsonStore::open(&cfg.data_dir, "rooms")?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config(),
        move |router| router.layer(Extension(rooms)),
    )
    .await?;
    Ok(())
}
