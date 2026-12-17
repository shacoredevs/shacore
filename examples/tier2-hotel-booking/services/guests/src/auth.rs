//! Who is calling? Every route is private unless marked `public`, so each
//! service needs ONE function that recognises callers. The real checking
//! lives in `hotel_common::auth`; this is the few lines that plug it in.

use hotel_common::auth::{user_from_authorization, CurrentUser};
use shacore::api::error::ApiError;
use shacore::api::extract::Header;

shacore::api::header_name!(Authorization, "Authorization");

#[shacore::auth]
async fn authenticate(header: Option<Header<Authorization>>) -> Result<CurrentUser, ApiError> {
    user_from_authorization(header.as_ref().map(|h| h.value()))
}
