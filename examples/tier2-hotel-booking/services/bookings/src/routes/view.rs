//! Reading bookings.

use crate::models::Booking;
use hotel_common::auth::CurrentUser;
use hotel_common::store::JsonStore;
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "reservation-views")]
pub mod api {
    use super::*;

    /// Your bookings. Staff see everybody's.
    #[shacore::api(method = GET, path = "/bookings")]
    pub async fn list_bookings(
        AuthData(user): AuthData<CurrentUser>,
        Extension(store): Extension<JsonStore<Booking>>,
    ) -> Json<Vec<Booking>> {
        Json(store.find(|b| user.is_staff() || b.guest_id == user.id))
    }

    /// One booking. Owner or staff only; anybody else gets 404.
    #[shacore::api(method = GET, path = "/bookings/:id")]
    pub async fn get_booking(
        AuthData(user): AuthData<CurrentUser>,
        Extension(store): Extension<JsonStore<Booking>>,
        Path(id): Path<u32>,
    ) -> Result<Json<Booking>, ApiError> {
        store
            .get(id)
            .filter(|b| user.is_staff() || b.guest_id == user.id)
            .map(Json)
            .ok_or_else(|| ApiError::not_found("no such booking"))
    }
}
