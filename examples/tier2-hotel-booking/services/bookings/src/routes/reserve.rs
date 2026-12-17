//! Creating and cancelling bookings.

use crate::dates;
use crate::models::{overlaps, Booking, NewBooking, CANCELLED, CONFIRMED};
use crate::rooms_client::fetch_room;
use hotel_common::auth::CurrentUser;
use hotel_common::store::JsonStore;
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "reservations")]
pub mod api {
    use super::*;

    /// Book a room for the signed-in guest.
    #[shacore::api(method = POST, path = "/bookings", status = 201)]
    pub async fn create_booking(
        AuthData(user): AuthData<CurrentUser>,
        Extension(store): Extension<JsonStore<Booking>>,
        Json(body): Json<NewBooking>,
    ) -> Result<(StatusCode, Json<Booking>), ApiError> {
        let nights = dates::nights(&body.check_in, &body.check_out, dates::today())
            .map_err(ApiError::invalid_argument)?;
        // The price comes from the rooms service. We never trust the client.
        let room = fetch_room(body.room_id).await?;
        let total = room
            .price_cents
            .checked_mul(nights as u32)
            .ok_or_else(|| ApiError::invalid_argument("total is too large"))?;
        let (a_in, a_out) = (
            dates::parse(&body.check_in).unwrap(),
            dates::parse(&body.check_out).unwrap(),
        );

        // The overlap check and the insert happen in ONE `transact`, so two
        // requests at the same moment cannot both take the same dates.
        let booking = store.transact(|all| {
            let clash = all.iter().any(|b| {
                b.room_id == body.room_id
                    && b.status == CONFIRMED
                    && overlaps(
                        a_in,
                        a_out,
                        dates::parse(&b.check_in).unwrap_or(0),
                        dates::parse(&b.check_out).unwrap_or(0),
                    )
            });
            if clash {
                return Err(ApiError::failed_precondition(
                    "that room is already booked for those dates",
                ));
            }
            let b = Booking {
                id: JsonStore::next_id(all),
                room_id: body.room_id,
                guest_id: user.id,
                check_in: body.check_in,
                check_out: body.check_out,
                nights: nights as u32,
                total_cents: total,
                status: CONFIRMED.into(),
            };
            all.push(b.clone());
            Ok(b)
        })?;
        Ok((StatusCode::CREATED, Json(booking)))
    }

    /// Cancel a booking (the row stays, marked `cancelled`). The owner or
    /// staff may do this. Somebody else's booking looks like a missing one.
    #[shacore::api(method = DELETE, path = "/bookings/:id")]
    pub async fn cancel_booking(
        AuthData(user): AuthData<CurrentUser>,
        Extension(store): Extension<JsonStore<Booking>>,
        Path(id): Path<u32>,
    ) -> Result<Json<Booking>, ApiError> {
        let updated = store.transact(|all| {
            let b = all
                .iter_mut()
                .find(|b| b.id == id && (user.is_staff() || b.guest_id == user.id))
                .ok_or_else(|| ApiError::not_found("no such booking"))?;
            b.status = CANCELLED.into();
            Ok::<_, ApiError>(b.clone())
        })?;
        Ok(Json(updated))
    }
}
