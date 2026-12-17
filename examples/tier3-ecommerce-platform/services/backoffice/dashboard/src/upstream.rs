//! The other services this one reads from.

use shacore::api::error::ApiError;
use shacore::clients::ServiceClient;
use shop_common::auth::service_token;

static ORDERS: ServiceClient = ServiceClient::new("orders");
static CATALOG: ServiceClient = ServiceClient::new("catalog");

/// Called once at start-up: fail fast on a missing or malformed address.
pub fn check_config() -> shacore::Result<()> {
    ORDERS
        .check()
        .map_err(|e| shacore::anyhow::anyhow!("{e}"))?;
    CATALOG
        .check()
        .map_err(|e| shacore::anyhow::anyhow!("{e}"))?;
    Ok(())
}

/// GET an `/internal/...` path of a service and read the JSON answer.
async fn fetch<T: shacore::serde::de::DeserializeOwned>(
    client: &ServiceClient,
    path: &str,
) -> Result<T, ApiError> {
    let fail = |what: &str, e: String| {
        shacore::core::log::error!(path, error = %e, "{what}");
        ApiError::unavailable("a data source is temporarily unavailable")
    };
    let resp = client
        .get(path)
        .bearer_auth(service_token()?)
        .send()
        .await
        .map_err(|e| fail("upstream unreachable", e.to_string()))?;
    if !resp.status().is_success() {
        return Err(fail("upstream error", resp.status().to_string()));
    }
    resp.json()
        .await
        .map_err(|e| fail("bad upstream answer", e.to_string()))
}

pub async fn orders_summary() -> Result<crate::summary::OrdersPart, ApiError> {
    fetch(&ORDERS, "/internal/orders/summary").await
}

pub async fn catalog_summary() -> Result<crate::summary::CatalogPart, ApiError> {
    fetch(&CATALOG, "/internal/products/summary").await
}
