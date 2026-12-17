//! The reports. Admins and managers only.

use crate::summary::{self, Summary};
use shacore::api::axum::extract::Extension;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shacore_cache::Cache;

#[shacore::service(name = "reports")]
pub mod api {
    use super::*;

    /// The latest numbers. Read from the cache, so it is instant and does
    /// not hammer the other services however many staff look at it.
    #[shacore::api(method = GET, path = "/dashboard/summary", roles = ["admin", "manager"])]
    pub async fn get_summary(
        Extension(cache): Extension<Cache>,
    ) -> Result<Json<Summary>, ApiError> {
        summary::latest(&cache).await.map(Json).ok_or_else(|| {
            ApiError::unavailable("numbers are not ready yet, try again in a moment")
        })
    }

    /// Rebuild the numbers right now instead of waiting for the next
    /// scheduled run. Admins only.
    #[shacore::api(method = POST, path = "/dashboard/refresh", roles = ["admin"])]
    pub async fn refresh_now(
        Extension(cache): Extension<Cache>,
    ) -> Result<Json<Summary>, ApiError> {
        summary::refresh(&cache).await.map(Json)
    }
}
