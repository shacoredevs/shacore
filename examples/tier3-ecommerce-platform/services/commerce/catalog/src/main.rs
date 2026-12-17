//! The `catalog` service: products, pictures and stock.
//!
//!   config.rs   settings         auth.rs     recognise callers
//!   models.rs   data + rules     state.rs    what handlers share (data, cache, storage)
//!   routes/     browse.rs (public reads) manage.rs (staff writes)
//!               images.rs (picture upload/download) internal.rs (stock, for other services)

mod auth;
mod config;
mod models;
mod routes;
mod state;

use shacore::api::axum::Extension;
use shacore::prelude::*;
use shacore_storage::Bucket;
use shop_common::store::JsonStore;

#[shacore::main]
async fn main() -> shacore::Result<()> {
    shacore::core::telemetry::init("catalog")?;
    let cfg: config::AppConfig = shacore::core::appconfig::load()?;
    let ctx = Context::from_env("catalog")?;
    shacore::api::engine::introspect_if_requested(&ctx)?;

    shop_common::auth::init_jwt_from_env()?;

    // Cloud storage if SHACORE_STORAGE is set, otherwise a local folder.
    let bucket = if std::env::var("SHACORE_STORAGE").is_ok() {
        Bucket::from_env()?
    } else {
        Bucket::local(&cfg.uploads_dir)?
    };
    let shared = state::Catalog {
        products: JsonStore::open(&cfg.data_dir, "products")?,
        cache: shop_common::cache::connect("catalog").await?,
        bucket,
        cache_ttl: std::time::Duration::from_secs(cfg.cache_ttl_secs),
    };

    shacore::api::engine::serve_with_security(
        ctx.clone(),
        ctx.config().bind_addr,
        cfg.security.to_config()?,
        move |router| router.layer(Extension(shared)),
    )
    .await?;
    Ok(())
}
