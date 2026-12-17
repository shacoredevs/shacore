//! Moving an order through payment and delivery. Staff only.

use crate::models::{staff_can_move, ChangeStatus, Order};
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shop_common::store::JsonStore;

#[shacore::service(name = "fulfilment")]
pub mod api {
    use super::*;

    /// Move an order forward: pending -> paid -> shipped -> delivered.
    /// (No real payment happens in this example: staff mark it paid.)
    /// Steps cannot be skipped or reversed; cancelling has its own route.
    #[shacore::api(method = PATCH, path = "/orders/:id/status", roles = ["admin", "manager"])]
    pub async fn change_status(
        Extension(orders): Extension<JsonStore<Order>>,
        Path(id): Path<u32>,
        Json(body): Json<ChangeStatus>,
    ) -> Result<Json<Order>, ApiError> {
        let order = orders.transact(|all| {
            let o = all
                .iter_mut()
                .find(|o| o.id == id)
                .ok_or_else(|| ApiError::not_found("no such order"))?;
            if !staff_can_move(&o.status, &body.status) {
                return Err(ApiError::failed_precondition(format!(
                    "cannot move an order from '{}' to '{}'",
                    o.status, body.status
                )));
            }
            o.status = body.status;
            Ok::<_, ApiError>(o.clone())
        })?;
        Ok(Json(order))
    }
}
