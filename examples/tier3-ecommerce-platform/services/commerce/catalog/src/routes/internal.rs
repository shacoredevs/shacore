//! Routes for OTHER SERVICES (role `service`). They live under `/internal/`
//! and the gateway never forwards that prefix, so shoppers cannot reach them
//! even with a valid login: a normal token has the wrong role (403).

use crate::models::{CatalogSummary, Product, StockChange, LOW_STOCK};
use crate::state::Catalog;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "catalog-internal")]
pub mod api {
    use super::*;

    /// Take `quantity` items out of stock. Fails (and changes nothing) if
    /// there are not enough. The check and the change happen in ONE
    /// transaction, so two orders cannot both take the last item.
    #[shacore::api(method = POST, path = "/internal/products/:id/reserve", roles = ["service"])]
    pub async fn reserve(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
        Json(body): Json<StockChange>,
    ) -> Result<Json<Product>, ApiError> {
        let product = c.products.transact(|all| {
            let p = all
                .iter_mut()
                .find(|p| p.id == id && p.active)
                .ok_or_else(|| ApiError::not_found("no such product"))?;
            if p.stock < body.quantity {
                return Err(ApiError::failed_precondition("not enough stock"));
            }
            p.stock -= body.quantity;
            Ok::<_, ApiError>(p.clone())
        })?;
        c.forget_list().await;
        Ok(Json(product))
    }

    /// Put `quantity` items back (an order was cancelled or failed).
    #[shacore::api(method = POST, path = "/internal/products/:id/release", roles = ["service"])]
    pub async fn release(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
        Json(body): Json<StockChange>,
    ) -> Result<Json<Product>, ApiError> {
        let product = c.products.transact(|all| {
            let p = all
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("no such product"))?;
            p.stock = p.stock.saturating_add(body.quantity);
            Ok::<_, ApiError>(p.clone())
        })?;
        c.forget_list().await;
        Ok(Json(product))
    }

    /// Counts for the back-office dashboard.
    #[shacore::api(method = GET, path = "/internal/products/summary", roles = ["service"])]
    pub async fn summary(Extension(c): Extension<Catalog>) -> Json<CatalogSummary> {
        let all = c.products.all();
        Json(CatalogSummary {
            products: all.len() as u32,
            active: all.iter().filter(|p| p.active).count() as u32,
            low_stock: all
                .iter()
                .filter(|p| p.active && p.stock <= LOW_STOCK)
                .count() as u32,
        })
    }
}
