//! Talking to the `rooms` service.
//!
//! `bookings` does not own room data, so it ASKS the `rooms` service. The
//! price always comes from there, never from the person booking.

use shacore::api::error::ApiError;
use shacore::clients::ServiceClient;

/// One shared client for the "rooms" service. Its address is read from the
/// environment variable `SHACORE_SERVICE_ROOMS_URL`.
static ROOMS: ServiceClient = ServiceClient::new("rooms");

/// What we need to know about a room.
#[shacore::model(no_schema)]
#[derive(Debug)]
pub struct RoomInfo {
    pub price_cents: u32,
    pub capacity: u8,
}

/// Called once at start-up.
pub fn check_config() -> shacore::Result<()> {
    ROOMS.check().map_err(|e| shacore::anyhow::anyhow!("{e}"))
}

/// Fetch a room from the `rooms` service.
/// * unknown or inactive room  -> 404
/// * `rooms` unreachable       -> 503 (and the details are logged, not shown)
pub async fn fetch_room(id: u32) -> Result<RoomInfo, ApiError> {
    let resp = ROOMS
        .get(&format!("/rooms/{id}"))
        .send()
        .await
        .map_err(|e| {
            shacore::core::log::error!(error = %e, "rooms service unreachable");
            ApiError::unavailable("room lookup is temporarily unavailable")
        })?;
    if resp.status() == 404 {
        return Err(ApiError::not_found("no such room"));
    }
    if !resp.status().is_success() {
        shacore::core::log::error!(status = %resp.status(), "rooms service error");
        return Err(ApiError::unavailable(
            "room lookup is temporarily unavailable",
        ));
    }
    resp.json::<RoomInfo>().await.map_err(|e| {
        shacore::core::log::error!(error = %e, "bad answer from rooms");
        ApiError::unavailable("room lookup is temporarily unavailable")
    })
}
