//! The "todos" capability: everything about todo items lives in this folder.
//!
//!   model.rs  the data shapes and input validation
//!   store.rs  where the data is kept
//!   mod.rs    (this file) the HTTP routes
//!
//! Keeping routes, data shapes and storage in separate files means each file
//! has one job, and `main.rs` stays short.

pub mod model;
pub mod store;

use model::{clean_title, ListFilter, NewTodo, Todo, UpdateTodo};
use shacore::api::axum::extract::{Extension, Path, Query};
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use store::{StoreError, TodoStore};

/// Turn a store problem into an HTTP error the caller will understand.
fn to_api_error(e: StoreError) -> ApiError {
    match e {
        StoreError::NotFound => ApiError::not_found("no todo with that id"),
        // The detail goes to the log; the caller only sees a generic message.
        StoreError::Io(detail) => {
            shacore::core::log::error!(%detail, "todo store failed");
            ApiError::internal("could not save the todo")
        }
    }
}

/// `#[shacore::service(name = "todos")]` groups every route inside this module
/// under the name "todos" in the generated API documentation and client. It
/// does NOT create a network boundary: this is still one single service.
/// (The module must be written inline, with braces, for the macro to see it.)
#[shacore::service(name = "todos")]
pub mod routes {
    use super::*;

    /// List todos. Add `?done=true` or `?done=false` to filter.
    ///
    /// No `public` flag, so this route is PRIVATE: callers must send a valid
    /// `X-API-Key` header or they get `401`.
    #[shacore::api(method = GET, path = "/todos")]
    pub async fn list_todos(
        Extension(store): Extension<TodoStore>,
        Query(filter): Query<ListFilter>,
    ) -> Json<Vec<Todo>> {
        Json(store.list(&filter))
    }

    /// Get one todo by id.
    #[shacore::api(method = GET, path = "/todos/:id")]
    pub async fn get_todo(
        Extension(store): Extension<TodoStore>,
        Path(id): Path<u32>,
    ) -> Result<Json<Todo>, ApiError> {
        store.get(id).map(Json).map_err(to_api_error)
    }

    /// Create a todo. Answers `201 Created` with the new todo.
    #[shacore::api(method = POST, path = "/todos", status = 201)]
    pub async fn create_todo(
        Extension(store): Extension<TodoStore>,
        Json(body): Json<NewTodo>,
    ) -> Result<(StatusCode, Json<Todo>), ApiError> {
        let title = clean_title(&body.title).map_err(ApiError::invalid_argument)?;
        let todo = store.create(title).map_err(to_api_error)?;
        Ok((StatusCode::CREATED, Json(todo)))
    }

    /// Change a todo's title and/or mark it done.
    #[shacore::api(method = PATCH, path = "/todos/:id")]
    pub async fn update_todo(
        Extension(store): Extension<TodoStore>,
        Path(id): Path<u32>,
        Json(body): Json<UpdateTodo>,
    ) -> Result<Json<Todo>, ApiError> {
        let new_title = match &body.title {
            Some(t) => Some(clean_title(t).map_err(ApiError::invalid_argument)?),
            None => None,
        };
        store
            .update(id, body, new_title)
            .map(Json)
            .map_err(to_api_error)
    }

    /// Delete a todo.
    #[shacore::api(method = DELETE, path = "/todos/:id", status = 204)]
    pub async fn delete_todo(
        Extension(store): Extension<TodoStore>,
        Path(id): Path<u32>,
    ) -> Result<StatusCode, ApiError> {
        store.delete(id).map_err(to_api_error)?;
        Ok(StatusCode::NO_CONTENT)
    }
}

/// A route anyone may call, because it says `public`. Handy for a landing
/// page or for checking which version is running.
#[shacore::api(method = GET, path = "/about", public)]
pub async fn about() -> &'static str {
    concat!(
        "todo-app ",
        env!("CARGO_PKG_VERSION"),
        " built with shacore"
    )
}
