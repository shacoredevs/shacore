//! AST parser and code generator for the `#[shacore::auth]` attribute
//! macro (see [`crate::auth`] for the public-facing documentation and
//! usage contract).
//!
//! Same design note as `route.rs`: this crate never depends on
//! `axum` — generated code only emits the path `::shacore::api::axum::
//! ...` as plain tokens, resolved when compiled inside the invoking
//! crate (which must depend on the `shacore` facade — see
//! `crate::route`'s docs for the full explanation of why).

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::{parse_macro_input, FnArg, ItemFn};

/// Expand a `#[shacore::auth]` invocation.
///
/// `item` must be an async fn taking **exactly one** parameter — any
/// type implementing `axum::extract::FromRequestParts` — and returning
/// `Result<T, shacore_api::error::ApiError>` for some `T: Clone + Send +
/// Sync + 'static`. That contract can't be fully checked here (proc
/// macros don't have type information), so a mismatched signature
/// produces a type error in the *generated* code at the call site rather
/// than a clean macro-time diagnostic — the same limitation
/// `route::expand` has for handler return types.
///
/// Emits, alongside the original function unchanged:
/// - A middleware function that extracts the one parameter, calls the
///   annotated function, and on success inserts the returned value into
///   request extensions before continuing. On failure (extraction
///   failed, or the annotated function itself returned `Err`), it also
///   continues — it does **not** short-circuit the request. Whether a
///   missing/invalid auth result actually matters for a given route is
///   entirely up to that route's own handler signature: a parameter of
///   [`AuthData<T>`](crate::auth::AuthData) rejects with
///   [`ApiError::unauthenticated`](crate::error::ApiError::unauthenticated)
///   when nothing was inserted, while `Option<AuthData<T>>` degrades to
///   `None` and the route keeps serving. A route that takes neither
///   never even notices whether this middleware ran. (An earlier version
///   of this macro had the middleware short-circuit the whole request on
///   any auth failure — which silently broke *every* route in a service
///   the moment `#[shacore::auth]` was used anywhere in it, not just the
///   routes meant to require it. Caught via an actual `curl` pass against
///   a running service with several unauthenticated routes alongside an
///   `#[shacore::auth]` handler — the unit tests alone didn't catch it,
///   because the hand-written test double they used to avoid depending
///   on this macro's codegen had quietly drifted from what this macro
///   actually generated.)
/// - A registration function wrapping a router with that middleware.
/// - An `inventory::submit!` registering it — see
///   `shacore_api::router::build`'s panic behavior if more than one
///   `#[shacore::auth]` handler ends up registered.
pub fn expand(item: TokenStream) -> TokenStream {
    let item_fn = parse_macro_input!(item as ItemFn);

    let params: Vec<&FnArg> = item_fn.sig.inputs.iter().collect();
    if params.len() != 1 {
        return syn::Error::new(
            Span::call_site(),
            format!(
                "`#[shacore::auth]` requires the annotated function to take exactly one \
                 parameter (an extractor for whatever identifies the caller — a header, a \
                 cookie, etc.), found {}",
                params.len()
            ),
        )
        .to_compile_error()
        .into();
    }

    let param_ty = match params[0] {
        FnArg::Typed(pat_type) => &pat_type.ty,
        FnArg::Receiver(_) => {
            return syn::Error::new(
                Span::call_site(),
                "`#[shacore::auth]` cannot be applied to a method taking `self`",
            )
            .to_compile_error()
            .into();
        }
    };

    let fn_name = &item_fn.sig.ident;

    let expanded = quote! {
        #item_fn

        // Hidden, generated: runs on every request (once applied via the
        // registration fn below). Extracts the auth handler's one
        // parameter and calls the annotated fn; on success, inserts the
        // resulting auth data into request extensions. On ANY failure
        // (the extractor's own rejection, or the annotated fn returning
        // `Err`), nothing is inserted — but the request is NOT rejected
        // here. Deliberately: this middleware has no way to know whether
        // the route being requested actually requires authentication, so
        // it never decides that on the route's behalf. Whether the
        // absence of inserted auth data matters is entirely up to the
        // route handler's own signature (`AuthData<T>` vs.
        // `Option<AuthData<T>>` vs. neither) — see this macro's `expand`
        // doc comment for the full reasoning, including the bug this
        // fixed.
        #[doc(hidden)]
        #[allow(non_snake_case)]
        async fn __shacore_auth_middleware(
            req: ::shacore::api::axum::extract::Request,
            next: ::shacore::api::axum::middleware::Next,
        ) -> ::shacore::api::axum::response::Response {
            use ::shacore::api::axum::extract::FromRequestParts;

            let (mut parts, body) = req.into_parts();
            if let Ok(extracted) =
                <#param_ty as FromRequestParts<()>>::from_request_parts(&mut parts, &()).await
            {
                if let Ok(auth_data) = #fn_name(extracted).await {
                    // Roles come from `shacore::api::auth::Identity` when the
                    // returned type implements it, otherwise there are none.
                    use ::shacore::api::auth::{ViaIdentity as _, ViaNone as _};
                    let roles = (&::shacore::api::auth::Probe(&auth_data)).roles_of();
                    parts
                        .extensions
                        .insert(::shacore::api::auth::Principal::new(roles));
                    parts.extensions.insert(auth_data);
                }
            }
            let req = ::shacore::api::axum::extract::Request::from_parts(parts, body);
            next.run(req).await
        }

        // Hidden, generated: wraps a router with the middleware above —
        // stored as a plain fn pointer in `AuthHandlerMeta`, same
        // function-pointer-not-closure reasoning as
        // `shacore_api::router::RouteMeta::register`.
        #[doc(hidden)]
        #[allow(non_snake_case)]
        fn __shacore_apply_auth_middleware(
            router: ::shacore::api::axum::Router,
        ) -> ::shacore::api::axum::Router {
            router.layer(::shacore::api::axum::middleware::from_fn(__shacore_auth_middleware))
        }

        ::shacore::api::inventory::submit! {
            ::shacore::api::auth::AuthHandlerMeta {
                apply: __shacore_apply_auth_middleware,
            }
        }
    };

    TokenStream::from(expanded)
}
