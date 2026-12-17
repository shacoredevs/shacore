//! Changing the catalog. Admins and managers only (deleting: admins only).

use crate::models::{validate, NewProduct, Product, UpdateProduct};
use crate::state::Catalog;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shop_common::store::JsonStore;

#[shacore::service(name = "catalog-management")]
pub mod api {
    use super::*;

    /// Add a product.
    #[shacore::api(method = POST, path = "/products", roles = ["admin", "manager"], status = 201)]
    pub async fn create_product(
        Extension(c): Extension<Catalog>,
        Json(body): Json<NewProduct>,
    ) -> Result<(StatusCode, Json<Product>), ApiError> {
        let description = body.description.unwrap_or_default();
        validate(&body.sku, &body.name, &description, body.price_cents)
            .map_err(ApiError::invalid_argument)?;
        let product = c.products.transact(|all| {
            if all.iter().any(|p| p.sku == body.sku) {
                return Err(ApiError::already_exists("that sku is already used"));
            }
            let p = Product {
                id: JsonStore::next_id(all),
                sku: body.sku,
                name: body.name.trim().to_string(),
                description,
                price_cents: body.price_cents,
                stock: body.stock,
                active: true,
                image: None,
            };
            all.push(p.clone());
            Ok(p)
        })?;
        c.forget_list().await;
        Ok((StatusCode::CREATED, Json(product)))
    }

    /// Change a product. Only the fields you send change.
    #[shacore::api(method = PATCH, path = "/products/:id", roles = ["admin", "manager"])]
    pub async fn update_product(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
        Json(body): Json<UpdateProduct>,
    ) -> Result<Json<Product>, ApiError> {
        let product = c.products.transact(|all| {
            let p = all
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("no such product"))?;
            let name = body.name.unwrap_or_else(|| p.name.clone());
            let description = body.description.unwrap_or_else(|| p.description.clone());
            let price = body.price_cents.unwrap_or(p.price_cents);
            validate(&p.sku, &name, &description, price).map_err(ApiError::invalid_argument)?;
            p.name = name.trim().to_string();
            p.description = description;
            p.price_cents = price;
            if let Some(s) = body.stock {
                p.stock = s;
            }
            if let Some(a) = body.active {
                p.active = a;
            }
            Ok::<_, ApiError>(p.clone())
        })?;
        c.forget_list().await;
        Ok(Json(product))
    }

    /// Delete a product for good (admins only). Managers should switch
    /// `active` off instead, which keeps old orders meaningful.
    #[shacore::api(method = DELETE, path = "/products/:id", roles = ["admin"], status = 204)]
    pub async fn delete_product(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
    ) -> Result<StatusCode, ApiError> {
        let image = c.products.transact(|all| {
            let pos = all
                .iter()
                .position(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("no such product"))?;
            Ok::<_, ApiError>(all.remove(pos).image)
        })?;
        if let Some(key) = image {
            // Best effort: a leftover file is harmless, a failed delete must not fail the request.
            let _ = c.bucket.delete(&key).await;
        }
        c.forget_list().await;
        Ok(StatusCode::NO_CONTENT)
    }
}
