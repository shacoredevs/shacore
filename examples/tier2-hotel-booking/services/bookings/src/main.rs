//! The `bookings` service: reserve, list and cancel stays.
//!
//!   config.rs    settings         auth.rs    recognise callers
//!   models.rs    data shapes      dates.rs   date maths (with tests)
//!   rooms_client.rs  asking the `rooms` service about a room
//!   routes/      reserve.rs (create + cancel), view.rs (read)

mod auth;
mod config;
mod dates;
mod models;
mod rooms_client;
mod routes;

use hotel_common::store::JsonStore;
use shacore::api::axum::Extension;
use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("bookings")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("bookings")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    // Fail at start-up (not on the first booking) if the rooms address is
    // missing or malformed.
    rooms_client::check_config()?;

    hotel_common::auth::init_jwt_from_env()?;
    let bookings: JsonStore<models::Booking> = JsonStore::open(&cfg.data_dir, "bookings")?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config(),
        move |router| router.layer(Extension(bookings)),
    )
    .await?;
    Ok(())
}
