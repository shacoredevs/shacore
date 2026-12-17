//! Talking to the `catalog` service.
//!
//! `orders` does not own product data, so it ASKS the catalog. Prices always
//! come from there, never from the shopper.

use shacore::api::error::ApiError;
use shacore::clients::ServiceClient;
use shop_common::auth::service_token;

/// One shared client for the "catalog" service. Its address is read from the
/// environment variable `SHACORE_SERVICE_CATALOG_URL`.
static CATALOG: ServiceClient = ServiceClient::new("catalog");

/// What we need to know about a product.
#[shacore::model(no_schema)]
#[derive(Clone, Debug)]
pub struct ProductInfo {
    pub id: u32,
    pub name: String,
    pub price_cents: u32,
    pub stock: u32,
}

/// Called once at start-up.
pub fn check_config() -> shacore::Result<()> {
    CATALOG.check().map_err(|e| shacore::anyhow::anyhow!("{e}"))
}

fn unavailable<E: std::fmt::Display>(what: &str, e: E) -> ApiError {
    // Details go to the log, never to the shopper.
    shacore::core::log::error!(error = %e, "{what}");
    ApiError::unavailable("the catalog is temporarily unavailable")
}

/// Look up an active product (public route of the catalog).
pub async fn fetch_product(id: u32) -> Result<ProductInfo, ApiError> {
    let resp = CATALOG
        .get(&format!("/products/{id}"))
        .send()
        .await
        .map_err(|e| unavailable("catalog unreachable", e))?;
    if resp.status() == 404 {
        return Err(ApiError::not_found(format!("product {id} does not exist")));
    }
    if !resp.status().is_success() {
        return Err(unavailable("catalog error", resp.status()));
    }
    resp.json::<ProductInfo>()
        .await
        .map_err(|e| unavailable("bad catalog answer", e))
}

#[shacore::model(no_schema)]
struct Quantity {
    quantity: u32,
}

/// Take stock for an order. Uses a short-lived `service` token.
pub async fn reserve(id: u32, quantity: u32) -> Result<(), ApiError> {
    let resp = CATALOG
        .post(&format!("/internal/products/{id}/reserve"))
        .bearer_auth(service_token()?)
        .json(&Quantity { quantity })
        .send()
        .await
        .map_err(|e| unavailable("catalog unreachable", e))?;
    match resp.status().as_u16() {
        200..=299 => Ok(()),
        400..=499 => Err(ApiError::failed_precondition(format!(
            "not enough stock for product {id}"
        ))),
        s => Err(unavailable("catalog error", s)),
    }
}

/// Give stock back. Best effort: a failure is logged, because by then the
/// shopper's request has already been decided.
pub async fn release(id: u32, quantity: u32) {
    let result = async {
        CATALOG
            .post(&format!("/internal/products/{id}/release"))
            .bearer_auth(service_token().map_err(|e| e.to_string())?)
            .json(&Quantity { quantity })
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    .await;
    if let Err(e) = result {
        shacore::core::log::error!(product = id, quantity, error = %e, "could not release stock");
    }
}
