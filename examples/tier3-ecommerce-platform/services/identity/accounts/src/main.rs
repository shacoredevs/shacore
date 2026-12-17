//! The `accounts` service: sign-up, sign-in, sessions and roles.
//!
//!   config.rs   settings        auth.rs    recognise callers
//!   models.rs   data + rules    routes/    session.rs (login/logout/me), admin.rs (user management)

mod auth;
mod config;
mod models;
mod routes;

use shacore::api::axum::Extension;
use shacore::prelude::*;
use shop_common::store::JsonStore;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("accounts")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("accounts")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    shop_common::auth::init_jwt_from_env()?;
    let users: JsonStore<models::User> = JsonStore::open(&cfg.data_dir, "users")?;
    // Turn the demo passwords of the seed file into hashes (first start only).
    models::bootstrap_passwords(&users)?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config()?,
        move |router| router.layer(Extension(users)),
    )
    .await?;
    Ok(())
}
