//! The `guests` service: sign-up, sign-in and profiles.
//!
//!   config.rs      settings            auth.rs     recognise callers
//!   models.rs      data + validation   routes/     account.rs, profile.rs

mod auth;
mod config;
mod models;
mod routes;

use hotel_common::store::JsonStore;
use shacore::api::axum::Extension;
use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("guests")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("guests")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    hotel_common::auth::init_jwt_from_env()?;
    let guests: JsonStore<models::Guest> = JsonStore::open(&cfg.data_dir, "guests")?;
    // Turn the demo passwords of the seed file into hashes (first start only).
    models::bootstrap_passwords(&guests)?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config(),
        move |router| router.layer(Extension(guests)),
    )
    .await?;
    Ok(())
}
