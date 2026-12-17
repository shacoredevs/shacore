//! # shacore-macro
//!
//! Compile-time AST introspection for shacore: the `#[shacore::api]`,
//! `#[shacore::service]`, and `#[shacore::auth]` attribute macros
//! that turn plain async functions into auto-registered, introspectable
//! API routes and auth handlers.
//!
//! Kept deliberately dependency-light — only `syn`, `quote`, and
//! `proc-macro2`. Never add `tokio`, `axum`, or any other runtime
//! dependency here: every crate in the workspace that uses these macros
//! pays the compile cost of whatever this crate depends on, at proc-macro
//! build time, before their own code even starts compiling.

#![deny(missing_docs)]

/// AST parsing and code generation for [`api`].
mod route;

/// AST parsing and code generation for [`service`].
mod schema;

/// AST parsing and code generation for [`auth`].
mod auth;

mod model;

mod runtime;

use proc_macro::TokenStream;

/// Registers an async function as a managed, auto-registered API route.
///
/// # Syntax
///
/// ```ignore
/// #[shacore::api(method = GET, path = "/hello/:name", public)]
/// async fn hello(name: Path<String>) -> impl IntoResponse {
///     format!("Hello, {name}!")
/// }
/// ```
///
/// At compile time, this parses the annotated function's signature and
/// the macro's own arguments, and emits an `inventory::submit!`
/// registration alongside the original function so
/// [`shacore_api::router::build`](https://docs.rs/shacore-api) attaches
/// it automatically — no manual `.route(...)` call needed. The macro is
/// additive: it never changes the annotated function's body or
/// signature, only adds two hidden items alongside it.
///
/// # Requires depending on the `shacore` facade crate
///
/// The generated code references Axum types via the path
/// `::shacore::api::axum::...`, which only resolves if the crate this
/// macro is invoked in depends on the `shacore` facade crate (with the
/// `api` feature enabled) — not on `shacore-api`/`shacore-macro`
/// directly. This is a deliberate design choice, not an oversight: it
/// keeps `shacore-macro` itself free of an `axum` dependency (see that
/// crate's docs) while still letting generated code reference Axum types
/// through a single, stable, always-available path.
#[proc_macro_attribute]
pub fn api(attr: TokenStream, item: TokenStream) -> TokenStream {
    route::expand(attr, item)
}

/// Marks a module as a service boundary, for future OpenAPI tag grouping.
///
/// # Syntax
///
/// ```ignore
/// #[shacore::service(name = "hello")]
/// mod hello_service {
///     // ...
/// }
/// ```
///
/// # Current status
///
/// Validates its `name` argument and injects a hidden constant naming
/// the service; does not yet retroactively tag routes defined inside the
/// module for OpenAPI grouping — cross-referencing a route's enclosing
/// module from an unrelated attribute-macro invocation isn't
/// straightforward with stable proc-macros (each attribute macro only
/// sees the single item it's attached to). That's a real feature to
/// build once `shacore-api::openapi` needs service-grouped tags, not a
/// bug today. Requires an inline module (`mod foo { ... }`), not a file
/// module (`mod foo;`).
#[proc_macro_attribute]
pub fn service(attr: TokenStream, item: TokenStream) -> TokenStream {
    schema::expand_service(attr, item)
}

/// Registers an async function as the application's auth handler.
///
/// # Syntax
///
/// ```ignore
/// #[shacore::auth]
/// async fn authenticate(
///     token: Option<Header<Authorization>>,
/// ) -> Result<CurrentUser, ApiError> {
///     let Some(token) = token else {
///         return Err(ApiError::unauthenticated("missing Authorization header"));
///     };
///     // validate token.value(), look up CurrentUser...
///     Ok(CurrentUser { id: 1 })
/// }
/// ```
///
/// The annotated function must take exactly one parameter (any extractor
/// implementing `axum::extract::FromRequestParts`) and return
/// `Result<T, ApiError>` for some `T: Clone + Send + Sync + 'static`.
///
/// # A deliberate simplification relative to Encore's auth model
///
/// This runs on *every* request rather than only when specific fields
/// are present, and there's no separate per-endpoint `auth: true` flag —
/// whether an endpoint requires authentication is instead expressed by
/// its own handler signature (`AuthData<T>` parameter = required,
/// `Option<AuthData<T>>` = optional). See
/// `shacore_api::auth`'s own module docs for the full rationale. At most
/// one `#[shacore::auth]` handler may exist in an application —
/// `shacore_api::router::build` panics at startup if it finds more than
/// one.
///
/// # Requires depending on the `shacore` facade crate
///
/// Same requirement, and the same reason, as [`api`] — generated
/// code references `::shacore::api::axum::...`, which only resolves
/// through the facade.
#[proc_macro_attribute]
pub fn auth(_attr: TokenStream, item: TokenStream) -> TokenStream {
    auth::expand(item)
}

/// Turns `async fn main` into a normal `main` that runs on shacore's async
/// runtime, so an application does not need `tokio` in its `Cargo.toml`.
///
/// ```ignore
/// #[shacore::main]
/// async fn main() -> shacore::Result<()> {
///     // ...start the service...
///     Ok(())
/// }
/// ```
///
/// The function keeps its name and return type; `?` and `return` work as
/// usual, and a returned `Err` makes the process exit with a failure code.
/// It takes no arguments.
#[proc_macro_attribute]
pub fn main(attr: TokenStream, item: TokenStream) -> TokenStream {
    runtime::expand_main(attr, item)
}

/// Like [`main`], for tests: `#[shacore::test] async fn it_works() { .. }`
/// becomes a normal `#[test]` that runs its body on a fresh
/// single-threaded runtime.
#[proc_macro_attribute]
pub fn test(attr: TokenStream, item: TokenStream) -> TokenStream {
    runtime::expand_test(attr, item)
}

/// Marks a struct or enum as a **data model** of the API: it can be sent
/// and received as JSON and described in the generated API documentation.
///
/// ```ignore
/// #[shacore::model]
/// #[derive(Clone, Debug)]
/// struct Todo { id: u32, title: String, done: bool }
/// ```
///
/// This is shorthand for deriving `Serialize`, `Deserialize` and
/// `JsonSchema` and pointing each at shacore's copy of its crate, so the
/// application depends on neither `serde` nor `schemars`. Options:
///
/// * `no_schema`: skip `JsonSchema` (for types holding foreign types that
///   do not implement it).
///
/// Other derives (`Clone`, `Debug`, ...) and `#[serde(...)]` field
/// attributes are written as usual.
///
/// Validation rules (`garde`) are the one exception: its derive macro
/// cannot be redirected, so a type that uses `#[derive(garde::Validate)]`
/// needs `garde` as a direct dependency of the application.
#[proc_macro_attribute]
pub fn model(attr: TokenStream, item: TokenStream) -> TokenStream {
    model::expand(attr, item)
}
