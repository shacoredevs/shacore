//! What every shopper may see. All `public`.

use crate::models::Product;
use crate::state::{Catalog, LIST_KEY};
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "catalog")]
pub mod api {
    use super::*;

    /// All active products. The answer is cached (Redis if configured), so a
    /// busy shop does not re-read the data on every page view.
    #[shacore::api(method = GET, path = "/products", public)]
    pub async fn list_products(
        Extension(c): Extension<Catalog>,
    ) -> Result<Json<Vec<Product>>, ApiError> {
        // 1. Try the cache. A broken cache must never break the shop: treat
        //    any cache error like "not there".
        if let Ok(Some(bytes)) = c.cache.get(LIST_KEY).await {
            if let Ok(list) = shacore::serde_json::from_slice::<Vec<Product>>(&bytes) {
                return Ok(Json(list));
            }
        }
        // 2. Read the real data and remember it for next time.
        let list = c.products.find(|p| p.active);
        if let Ok(json) = shacore::serde_json::to_vec(&list) {
            if let Err(e) = c.cache.set_with_ttl(LIST_KEY, json, c.cache_ttl).await {
                shacore::core::log::warn!(error = %e, "could not fill the product-list cache");
            }
        }
        Ok(Json(list))
    }

    /// One product. Inactive products look exactly like missing ones.
    #[shacore::api(method = GET, path = "/products/:id", public)]
    pub async fn get_product(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
    ) -> Result<Json<Product>, ApiError> {
        c.products
            .get(id)
            .filter(|p| p.active)
            .map(Json)
            .ok_or_else(|| ApiError::not_found("no such product"))
    }
}
