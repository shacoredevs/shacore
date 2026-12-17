//! Routes for signed-in callers. Private (no `public`).

use crate::models::{Guest, GuestView};
use hotel_common::auth::CurrentUser;
use hotel_common::store::JsonStore;
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::Extension;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;

#[shacore::service(name = "profiles")]
pub mod api {
    use super::*;

    /// The signed-in guest's own profile. `AuthData<CurrentUser>` hands the
    /// handler the identity that `#[shacore::auth]` found.
    #[shacore::api(method = GET, path = "/me")]
    pub async fn me(
        AuthData(user): AuthData<CurrentUser>,
        Extension(guests): Extension<JsonStore<Guest>>,
    ) -> Result<Json<GuestView>, ApiError> {
        guests
            .get(user.id)
            .map(|g| Json(GuestView::from(&g)))
            .ok_or_else(|| ApiError::not_found("account no longer exists"))
    }

    /// Every guest. Staff only.
    #[shacore::api(method = GET, path = "/guests", roles = ["staff"])]
    pub async fn list_guests(
        Extension(guests): Extension<JsonStore<Guest>>,
    ) -> Json<Vec<GuestView>> {
        Json(guests.all().iter().map(GuestView::from).collect())
    }
}
