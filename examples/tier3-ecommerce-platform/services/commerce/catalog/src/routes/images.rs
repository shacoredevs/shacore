//! Product pictures, kept in object storage (a local folder by default).

use crate::models::{sniff_image, Product};
use crate::state::Catalog;
use shacore::api::axum::body::Bytes;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::http::{header::CONTENT_TYPE, HeaderName};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

/// Largest picture accepted (the service also limits the whole request body).
const MAX_IMAGE_BYTES: usize = 1024 * 1024;

#[shacore::service(name = "product-images")]
pub mod api {
    use super::*;

    /// Upload or replace a product's picture. Send the raw file as the
    /// request body (PNG or JPEG, at most 1 MiB).
    #[shacore::api(method = PUT, path = "/products/:id/image", roles = ["admin", "manager"])]
    pub async fn upload_image(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
        body: Bytes,
    ) -> Result<Json<Product>, ApiError> {
        if body.len() > MAX_IMAGE_BYTES {
            return Err(ApiError::invalid_argument("picture must be at most 1 MiB"));
        }
        // Trust the file's own first bytes, not the Content-Type header.
        let ext = sniff_image(&body)
            .ok_or_else(|| ApiError::invalid_argument("only PNG and JPEG pictures are accepted"))?;
        if c.products.get(id).is_none() {
            return Err(ApiError::not_found("no such product"));
        }
        // The key is built by US from the numeric id: user input never
        // becomes part of a storage path.
        let key = format!("products/{id}.{ext}");
        c.bucket.upload(&key, body).await.map_err(|e| {
            shacore::core::log::error!(error = %e, "picture upload failed");
            ApiError::unavailable("could not store the picture")
        })?;
        let product = c.products.transact(|all| {
            let p = all
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("no such product"))?;
            // Replacing a .png by a .jpg: remember the new key only.
            p.image = Some(key.clone());
            Ok::<_, ApiError>(p.clone())
        })?;
        c.forget_list().await;
        Ok(Json(product))
    }

    /// Download a product's picture.
    #[shacore::api(method = GET, path = "/products/:id/image", public)]
    pub async fn get_image(
        Extension(c): Extension<Catalog>,
        Path(id): Path<u32>,
    ) -> Result<([(HeaderName, &'static str); 1], Bytes), ApiError> {
        let key = c
            .products
            .get(id)
            .filter(|p| p.active)
            .and_then(|p| p.image)
            .ok_or_else(|| ApiError::not_found("no picture"))?;
        let bytes = c
            .bucket
            .download(&key)
            .await
            .map_err(|_| ApiError::not_found("no picture"))?;
        let mime = if key.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        Ok(([(CONTENT_TYPE, mime)], bytes))
    }
}
