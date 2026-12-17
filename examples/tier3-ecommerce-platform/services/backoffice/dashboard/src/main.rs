//! The `dashboard` service: numbers for the back office.
//!
//!   config.rs    settings       auth.rs     recognise callers
//!   upstream.rs  asking the `orders` and `catalog` services
//!   summary.rs   building + caching the summary (used by the job AND a route)
//!   routes/      reports.rs

mod auth;
mod config;
mod routes;
mod summary;
mod upstream;

use shacore::api::axum::Extension;
use shacore::prelude::*;
use shacore_cron::{Schedule, Scheduler};
use std::time::Duration;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("dashboard")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("dashboard")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    upstream::check_config()?;
    shop_common::auth::init_jwt_from_env()?;
    let cache = shop_common::cache::connect("dashboard").await?;

    // A background job that rebuilds the summary every `refresh_every_secs`
    // seconds. `.exclusive(cache)` means: when several copies of this service
    // run against the same Redis, only ONE of them does each refresh.
    let job_cache = cache.clone();
    let scheduler = Scheduler::new().exclusive(cache.clone()).job(
        "refresh-summary",
        Schedule::every(Duration::from_secs(cfg.refresh_every_secs.max(5))).run_on_start(),
        move || {
            let cache = job_cache.clone();
            async move {
                summary::refresh(&cache)
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        },
    );
    // `pending()` = "never stop": the job ends when the process ends.
    shacore::tokio::spawn(scheduler.run(std::future::pending()));

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config()?,
        move |router| router.layer(Extension(cache)),
    )
    .await?;
    Ok(())
}
