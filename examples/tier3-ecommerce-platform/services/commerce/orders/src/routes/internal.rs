//! Routes for OTHER SERVICES (role `service`); the gateway never forwards `/internal/`.

use crate::models::*;
use shacore::api::axum::extract::Extension;
use shacore::api::axum::Json;
use shop_common::store::JsonStore;

#[shacore::service(name = "orders-internal")]
pub mod api {
    use super::*;

    /// Counts and revenue for the back-office dashboard.
    #[shacore::api(method = GET, path = "/internal/orders/summary", roles = ["service"])]
    pub async fn summary(Extension(orders): Extension<JsonStore<Order>>) -> Json<OrderSummary> {
        let all = orders.all();
        let count = |s: &str| all.iter().filter(|o| o.status == s).count() as u32;
        Json(OrderSummary {
            orders: all.len() as u32,
            pending: count(PENDING),
            paid: count(PAID),
            shipped: count(SHIPPED),
            delivered: count(DELIVERED),
            cancelled: count(CANCELLED),
            revenue_cents: all
                .iter()
                .filter(|o| [PAID, SHIPPED, DELIVERED].contains(&o.status.as_str()))
                .map(|o| o.total_cents)
                .sum(),
        })
    }
}
