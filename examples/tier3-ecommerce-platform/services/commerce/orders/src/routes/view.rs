//! Reading orders.

use crate::models::Order;
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shop_common::auth::CurrentUser;
use shop_common::store::JsonStore;

#[shacore::service(name = "order-views")]
pub mod api {
    use super::*;

    /// Your orders. Admins and managers see everybody's.
    #[shacore::api(method = GET, path = "/orders")]
    pub async fn list_orders(
        AuthData(user): AuthData<CurrentUser>,
        Extension(orders): Extension<JsonStore<Order>>,
    ) -> Json<Vec<Order>> {
        Json(orders.find(|o| user.is_staff() || o.customer_id == user.id))
    }

    /// One order. Owner or staff only; anybody else gets 404.
    #[shacore::api(method = GET, path = "/orders/:id")]
    pub async fn get_order(
        AuthData(user): AuthData<CurrentUser>,
        Extension(orders): Extension<JsonStore<Order>>,
        Path(id): Path<u32>,
    ) -> Result<Json<Order>, ApiError> {
        orders
            .get(id)
            .filter(|o| user.is_staff() || o.customer_id == user.id)
            .map(Json)
            .ok_or_else(|| ApiError::not_found("no such order"))
    }
}
