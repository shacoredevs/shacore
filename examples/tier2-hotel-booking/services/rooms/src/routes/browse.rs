//! Routes anyone may call: looking at rooms. They say `public`.

use crate::models::{Room, RoomFilter};
use hotel_common::store::JsonStore;
use shacore::api::axum::extract::{Extension, Path, Query};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

/// `#[shacore::service]` groups these routes under the name "rooms" in the
/// generated API documentation and client. (Must be an inline module.)
#[shacore::service(name = "rooms")]
pub mod api {
    use super::*;

    /// List the rooms guests can book. Filter with `?kind=`, `?max_price_cents=`, `?guests=`.
    #[shacore::api(method = GET, path = "/rooms", public)]
    pub async fn list_rooms(
        Extension(rooms): Extension<JsonStore<Room>>,
        Query(f): Query<RoomFilter>,
    ) -> Json<Vec<Room>> {
        Json(rooms.find(|r| {
            r.active
                && f.kind.as_ref().map_or(true, |k| &r.kind == k)
                && f.max_price_cents.map_or(true, |m| r.price_cents <= m)
                && f.guests.map_or(true, |g| r.capacity >= g)
        }))
    }

    /// One room by id. Other services (like `bookings`) call this too.
    #[shacore::api(method = GET, path = "/rooms/:id", public)]
    pub async fn get_room(
        Extension(rooms): Extension<JsonStore<Room>>,
        Path(id): Path<u32>,
    ) -> Result<Json<Room>, ApiError> {
        // Inactive rooms look exactly like missing ones.
        rooms
            .get(id)
            .filter(|r| r.active)
            .map(Json)
            .ok_or_else(|| ApiError::not_found("no such room"))
    }
}
