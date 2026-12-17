//! Who is calling? Every route is private unless marked `public`, so each
//! service needs ONE function that recognises callers. It accepts either an
//! `Authorization: Bearer` header or the `shop_session` cookie; the real
//! checking lives in `shop_common::auth`.

use shacore::api::error::ApiError;
use shop_common::auth::{Credentials, CurrentUser};

#[shacore::auth]
async fn authenticate(credentials: Credentials) -> Result<CurrentUser, ApiError> {
    credentials.user()
}
