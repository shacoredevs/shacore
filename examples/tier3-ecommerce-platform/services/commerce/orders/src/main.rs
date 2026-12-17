//! The `orders` service: turn a shopping list into an order.
//!
//!   config.rs         settings            auth.rs      recognise callers
//!   models.rs         data + rules        catalog_client.rs  asking the `catalog` service
//!   routes/           place.rs (create + cancel), view.rs (read),
//!                     fulfil.rs (staff updates), internal.rs (for other services)

mod auth;
mod catalog_client;
mod config;
mod models;
mod routes;

use shacore::api::axum::Extension;
use shacore::prelude::*;
use shop_common::store::JsonStore;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("orders")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("orders")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    // Fail at start-up (not on the first order) if the catalog address is
    // missing or malformed.
    catalog_client::check_config()?;

    shop_common::auth::init_jwt_from_env()?;
    let orders: JsonStore<models::Order> = JsonStore::open(&cfg.data_dir, "orders")?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config()?,
        move |router| router.layer(Extension(orders)),
    )
    .await?;
    Ok(())
}
