//! Routes only hotel STAFF may call. They are private (no `public`) and add
//! `roles = ["staff"]`: callers without a token get 401, callers with the
//! wrong role get 403, and the handler body never runs for either.

use crate::models::{validate, NewRoom, Room, UpdateRoom};
use hotel_common::store::JsonStore;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "room-management")]
pub mod api {
    use super::*;

    /// Add a room.
    #[shacore::api(method = POST, path = "/rooms", roles = ["staff"], status = 201)]
    pub async fn create_room(
        Extension(rooms): Extension<JsonStore<Room>>,
        Json(body): Json<NewRoom>,
    ) -> Result<(StatusCode, Json<Room>), ApiError> {
        validate(&body.number, &body.kind, body.price_cents, body.capacity)
            .map_err(ApiError::invalid_argument)?;
        let room = rooms.transact(|all| {
            if all.iter().any(|r| r.number == body.number) {
                return Err(ApiError::already_exists("a room with that number exists"));
            }
            let room = Room {
                id: JsonStore::next_id(all),
                number: body.number,
                kind: body.kind,
                price_cents: body.price_cents,
                capacity: body.capacity,
                active: true,
            };
            all.push(room.clone());
            Ok(room)
        })?;
        Ok((StatusCode::CREATED, Json(room)))
    }

    /// Change a room (price, capacity, hide it with `active: false`, ...).
    #[shacore::api(method = PATCH, path = "/rooms/:id", roles = ["staff"])]
    pub async fn update_room(
        Extension(rooms): Extension<JsonStore<Room>>,
        Path(id): Path<u32>,
        Json(body): Json<UpdateRoom>,
    ) -> Result<Json<Room>, ApiError> {
        let room = rooms.transact(|all| {
            let room = all
                .iter_mut()
                .find(|r| r.id == id)
                .ok_or_else(|| ApiError::not_found("no such room"))?;
            let mut next = room.clone();
            if let Some(v) = body.number {
                next.number = v;
            }
            if let Some(v) = body.kind {
                next.kind = v;
            }
            if let Some(v) = body.price_cents {
                next.price_cents = v;
            }
            if let Some(v) = body.capacity {
                next.capacity = v;
            }
            if let Some(v) = body.active {
                next.active = v;
            }
            validate(&next.number, &next.kind, next.price_cents, next.capacity)
                .map_err(ApiError::invalid_argument)?;
            *room = next.clone();
            Ok::<_, ApiError>(next)
        })?;
        Ok(Json(room))
    }

    /// Remove a room for good.
    #[shacore::api(method = DELETE, path = "/rooms/:id", roles = ["staff"], status = 204)]
    pub async fn delete_room(
        Extension(rooms): Extension<JsonStore<Room>>,
        Path(id): Path<u32>,
    ) -> Result<StatusCode, ApiError> {
        rooms.transact(|all| {
            let before = all.len();
            all.retain(|r| r.id != id);
            if all.len() == before {
                return Err(ApiError::not_found("no such room"));
            }
            Ok::<_, ApiError>(())
        })?;
        Ok(StatusCode::NO_CONTENT)
    }
}
