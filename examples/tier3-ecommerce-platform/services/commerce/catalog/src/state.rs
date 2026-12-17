//! Everything the catalog's handlers share. One value, cloned cheaply per
//! request (every field is a handle to shared data).

use crate::models::Product;
use shacore_cache::Cache;
use shacore_storage::Bucket;
use shop_common::store::JsonStore;
use std::time::Duration;

/// Cache key of the public product list.
pub const LIST_KEY: &str = "catalog:products";

#[derive(Clone)]
pub struct Catalog {
    pub products: JsonStore<Product>,
    pub cache: Cache,
    pub bucket: Bucket,
    pub cache_ttl: Duration,
}

impl Catalog {
    /// Forget the cached list. Call after EVERY change to a product, or
    /// shoppers would see stale prices.
    pub async fn forget_list(&self) {
        // A cache failure must not fail the real change: log and go on. The
        // entry expires by itself within `cache_ttl` anyway.
        if let Err(e) = self.cache.delete(LIST_KEY).await {
            shacore::core::log::warn!(error = %e, "could not clear the product-list cache");
        }
    }
}
