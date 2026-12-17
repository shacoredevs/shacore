//! Building the summary and keeping it in the cache.

use crate::upstream;
use shacore::api::error::ApiError;
use shacore_cache::Cache;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Cache key of the latest summary.
pub const KEY: &str = "dashboard:summary";
/// If the job stops, the old numbers disappear after this long rather than
/// being shown as if they were fresh.
const KEEP_FOR: Duration = Duration::from_secs(15 * 60);

#[shacore::model]
#[derive(Clone, Debug)]
pub struct OrdersPart {
    pub orders: u32,
    pub pending: u32,
    pub paid: u32,
    pub shipped: u32,
    pub delivered: u32,
    pub cancelled: u32,
    pub revenue_cents: u64,
}

#[shacore::model]
#[derive(Clone, Debug)]
pub struct CatalogPart {
    pub products: u32,
    pub active: u32,
    pub low_stock: u32,
}

/// What `GET /dashboard/summary` returns.
#[shacore::model]
#[derive(Clone, Debug)]
pub struct Summary {
    /// When the numbers were computed (seconds since 1970).
    pub generated_at: u64,
    pub orders: OrdersPart,
    pub catalog: CatalogPart,
}

/// Ask the other services, then cache the answer. Runs from the background
/// job AND from `POST /dashboard/refresh`.
pub async fn refresh(cache: &Cache) -> Result<Summary, ApiError> {
    let summary = Summary {
        generated_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        orders: upstream::orders_summary().await?,
        catalog: upstream::catalog_summary().await?,
    };
    let json =
        shacore::serde_json::to_vec(&summary).map_err(|e| ApiError::internal(e.to_string()))?;
    cache
        .set_with_ttl(KEY, json, KEEP_FOR)
        .await
        .map_err(|e| ApiError::internal(format!("cache write failed: {e}")))?;
    Ok(summary)
}

/// The latest cached summary, if there is one.
pub async fn latest(cache: &Cache) -> Option<Summary> {
    let bytes = cache.get(KEY).await.ok()??;
    shacore::serde_json::from_slice(&bytes).ok()
}
