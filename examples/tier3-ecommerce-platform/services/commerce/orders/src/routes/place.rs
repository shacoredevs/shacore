//! Placing and cancelling orders.

use crate::catalog_client::{fetch_product, release, reserve};
use crate::models::{
    is_cancellable, validate_lines, NewOrder, Order, OrderItem, CANCELLED, PENDING,
};
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shop_common::auth::CurrentUser;
use shop_common::store::JsonStore;

#[shacore::service(name = "checkout")]
pub mod api {
    use super::*;

    /// Place an order for the signed-in customer.
    ///
    /// Steps: (1) check the shape; (2) read every product's REAL price from
    /// the catalog; (3) reserve the stock; (4) save the order. If any step
    /// after 3 fails, the stock is given back, so nothing is lost.
    #[shacore::api(method = POST, path = "/orders", roles = ["customer"], status = 201)]
    pub async fn place_order(
        AuthData(user): AuthData<CurrentUser>,
        Extension(orders): Extension<JsonStore<Order>>,
        Json(body): Json<NewOrder>,
    ) -> Result<(StatusCode, Json<Order>), ApiError> {
        validate_lines(&body.items).map_err(ApiError::invalid_argument)?;

        // (2) Prices and names come from the catalog, never from the client.
        let mut items = Vec::new();
        let mut total: u64 = 0;
        for line in &body.items {
            let p = fetch_product(line.product_id).await?;
            if p.stock < line.quantity {
                return Err(ApiError::failed_precondition(format!(
                    "not enough stock for '{}'",
                    p.name
                )));
            }
            total += u64::from(p.price_cents) * u64::from(line.quantity);
            items.push(OrderItem {
                product_id: p.id,
                name: p.name,
                unit_price_cents: p.price_cents,
                quantity: line.quantity,
            });
        }

        // (3) Reserve stock line by line; undo on the first failure.
        let mut reserved: Vec<(u32, u32)> = Vec::new();
        for it in &items {
            if let Err(e) = reserve(it.product_id, it.quantity).await {
                for (id, q) in reserved {
                    release(id, q).await;
                }
                return Err(e);
            }
            reserved.push((it.product_id, it.quantity));
        }

        // (4) Save.
        let saved = orders.transact(|all| {
            let o = Order {
                id: JsonStore::next_id(all),
                customer_id: user.id,
                status: PENDING.into(),
                total_cents: total,
                items,
            };
            all.push(o.clone());
            Ok::<_, ApiError>(o)
        });
        match saved {
            Ok(o) => Ok((StatusCode::CREATED, Json(o))),
            Err(e) => {
                for (id, q) in reserved {
                    release(id, q).await;
                }
                Err(e)
            }
        }
    }

    /// Cancel an order and put its stock back. Customers can cancel their
    /// own order while it is `pending`; staff can also cancel a `paid` one.
    /// Somebody else's order looks like a missing one.
    #[shacore::api(method = POST, path = "/orders/:id/cancel")]
    pub async fn cancel_order(
        AuthData(user): AuthData<CurrentUser>,
        Extension(orders): Extension<JsonStore<Order>>,
        Path(id): Path<u32>,
    ) -> Result<Json<Order>, ApiError> {
        let order = orders.transact(|all| {
            let o = all
                .iter_mut()
                .find(|o| o.id == id && (user.is_staff() || o.customer_id == user.id))
                .ok_or_else(|| ApiError::not_found("no such order"))?;
            if !is_cancellable(&o.status, user.is_staff()) {
                return Err(ApiError::failed_precondition(
                    "this order can no longer be cancelled",
                ));
            }
            o.status = CANCELLED.into();
            Ok::<_, ApiError>(o.clone())
        })?;
        for it in &order.items {
            release(it.product_id, it.quantity).await;
        }
        Ok(Json(order))
    }
}
