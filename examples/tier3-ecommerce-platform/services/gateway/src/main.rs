//! The gateway: the ONE service the outside world talks to.
//!
//! Browsers and apps call the gateway; the gateway checks the request
//! (CORS, CSRF, rate limit, size limit, allowed path) and forwards it to the
//! right internal service. The internal services are never exposed.
//!
//!   config.rs   settings + routing table     proxy.rs   forwarding a request

mod config;
mod proxy;

use shacore::api::axum::Extension;
use shacore::prelude::*;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("gateway")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("gateway")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    // Turn the routing table into ready-to-use routes. An unknown service
    // name or bad prefix stops the gateway from starting.
    let table = proxy::Table::build(&cfg.routes, cfg.security.max_body_bytes)?;
    // Check every service address now, not on the first request.
    table.check_services()?;

    // `to_config` turns CSRF on and REFUSES to start without SHACORE_CSRF_SECRET.
    let security = cfg.security.to_config()?;

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        security,
        // `fallback` = "any request no other route matched": that is every
        // request, because the gateway has no routes of its own.
        move |router| router.fallback(proxy::forward).layer(Extension(table)),
    )
    .await?;
    Ok(())
}
