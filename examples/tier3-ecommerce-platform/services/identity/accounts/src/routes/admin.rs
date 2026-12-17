//! User management for staff.

use crate::models::{ChangeRole, User, UserView, ROLES};
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::{Extension, Path};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shop_common::auth::CurrentUser;
use shop_common::store::JsonStore;

#[shacore::service(name = "user-admin")]
pub mod api {
    use super::*;

    /// Every user. Admins and managers only.
    #[shacore::api(method = GET, path = "/users", roles = ["admin", "manager"])]
    pub async fn list_users(Extension(users): Extension<JsonStore<User>>) -> Json<Vec<UserView>> {
        Json(users.all().iter().map(UserView::from).collect())
    }

    /// Change someone's role. Admins only. You cannot change your OWN role,
    /// so the last admin can never lock everybody out by accident.
    #[shacore::api(method = PATCH, path = "/users/:id/role", roles = ["admin"])]
    pub async fn change_role(
        AuthData(me): AuthData<CurrentUser>,
        Extension(users): Extension<JsonStore<User>>,
        Path(id): Path<u32>,
        Json(body): Json<ChangeRole>,
    ) -> Result<Json<UserView>, ApiError> {
        if !ROLES.contains(&body.role.as_str()) {
            return Err(ApiError::invalid_argument(
                "role must be admin, manager or customer",
            ));
        }
        if id == me.id {
            return Err(ApiError::failed_precondition(
                "you cannot change your own role",
            ));
        }
        let view = users.transact(|all| {
            let u = all
                .iter_mut()
                .find(|u| u.id == id)
                .ok_or_else(|| ApiError::not_found("no such user"))?;
            u.role = body.role;
            Ok::<_, ApiError>(UserView::from(&*u))
        })?;
        Ok(Json(view))
    }
}
