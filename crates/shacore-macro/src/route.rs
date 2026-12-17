//! AST parser and code generator for the `#[shacore::api]` attribute
//! macro (see [`crate::route`] for the public-facing documentation and
//! usage syntax).
//!
//! # Design note: why generated code references `::shacore::api::...`
//!
//! This crate deliberately does not depend on `axum` (see the crate-level
//! docs in `lib.rs`). The code emitted below therefore never mentions an
//! `axum` type directly in *this* crate's own source — it only emits
//! `TokenStream`s containing the path `::shacore::api::axum::...` as
//! plain identifiers. Those identifiers are resolved later, when the
//! generated code is compiled as part of whatever crate invoked
//! `#[shacore::api]` — and for that path to resolve, that crate must
//! depend on the `shacore` facade crate (which re-exports `axum` at
//! `shacore::api::axum` specifically so this always has somewhere stable
//! to point). Invoking this macro from a crate that depends on
//! `shacore-api` directly, without also depending on `shacore`, is
//! unsupported for exactly this reason.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{format_ident, quote};
use syn::{
    parse::{Parse, ParseStream},
    parse_macro_input, Ident, ItemFn, LitStr, Result, Token,
};

/// Parsed arguments of `#[shacore::api(method = ..., path = "...")]`.
struct EndpointArgs {
    /// The HTTP method identifier as written, e.g. `GET`. Validated (and
    /// mapped to the corresponding Axum routing function) by
    /// `method_to_axum_fn` below.
    method: Ident,
    /// The URL path this route is mounted at, e.g. `"/hello/:name"`.
    path: LitStr,
    /// Success status documented in OpenAPI (default 200). Documentation
    /// only: the handler still decides the real status it returns.
    status: Option<syn::LitInt>,
    /// `public`: anyone may call the route. Without it the route is
    /// **private**: callers must be authenticated.
    public: bool,
    /// `roles = ["admin", ...]`: the caller must have at least one of them.
    roles: Vec<LitStr>,
}

impl Parse for EndpointArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut method: Option<Ident> = None;
        let mut path: Option<LitStr> = None;
        let mut status: Option<syn::LitInt> = None;
        let mut public = false;
        let mut roles: Vec<LitStr> = Vec::new();

        while !input.is_empty() {
            let key: Ident = input.parse()?;

            // `public` may be written bare (`public`) or as `public = true`.
            if key == "public" {
                public = if input.peek(Token![=]) {
                    input.parse::<Token![=]>()?;
                    input.parse::<syn::LitBool>()?.value
                } else {
                    true
                };
                if input.peek(Token![,]) {
                    input.parse::<Token![,]>()?;
                }
                continue;
            }

            input.parse::<Token![=]>()?;

            if key == "method" {
                method = Some(input.parse()?);
            } else if key == "path" {
                path = Some(input.parse()?);
            } else if key == "status" {
                status = Some(input.parse()?);
            } else if key == "roles" {
                let content;
                syn::bracketed!(content in input);
                roles =
                    syn::punctuated::Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?
                        .into_iter()
                        .collect();
            } else {
                return Err(syn::Error::new(
                    key.span(),
                    format!(
                        "unknown `#[shacore::api]` argument `{key}`; expected `method`, `path`, `status`, `public` or `roles`"
                    ),
                ));
            }

            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }

        let method = method.ok_or_else(|| {
            syn::Error::new(
                Span::call_site(),
                "`#[shacore::api]` requires a `method = ...` argument, e.g. `method = GET`",
            )
        })?;
        let path = path.ok_or_else(|| {
            syn::Error::new(
                Span::call_site(),
                "`#[shacore::api]` requires a `path = \"...\"` argument, e.g. `path = \"/hello\"`",
            )
        })?;

        if public && !roles.is_empty() {
            return Err(syn::Error::new(
                Span::call_site(),
                "a `public` route cannot also require `roles`: public means anyone may call it",
            ));
        }

        Ok(EndpointArgs {
            method,
            path,
            status,
            public,
            roles,
        })
    }
}

/// Map an HTTP method identifier (`GET`, `post`, `Delete`, ...) onto the
/// corresponding `axum::routing::*` function name. Case-insensitive so
/// `method = GET` and `method = get` both work.
fn method_to_axum_fn(method: &Ident) -> Result<Ident> {
    let fn_name = match method.to_string().to_ascii_uppercase().as_str() {
        "GET" => "get",
        "POST" => "post",
        "PUT" => "put",
        "DELETE" => "delete",
        "PATCH" => "patch",
        "HEAD" => "head",
        "OPTIONS" => "options",
        "TRACE" => "trace",
        other => {
            return Err(syn::Error::new(
                method.span(),
                format!(
                    "unsupported HTTP method `{other}` in `#[shacore::api]`; expected one \
                     of GET, POST, PUT, DELETE, PATCH, HEAD, OPTIONS, TRACE"
                ),
            ))
        }
    };
    Ok(Ident::new(fn_name, method.span()))
}

// ---------------------------------------------------------------------------
// Signature analysis for OpenAPI. Purely syntactic: the macro sees tokens, not
// resolved types, so it recognises extractors by the *last path segment*
// (`Json`, `Query`, `Path`, `AuthData`). A type alias or a differently named
// wrapper simply isn't documented; it is never a compile error.
// ---------------------------------------------------------------------------

use syn::{FnArg, GenericArgument, PathArguments, ReturnType, Type};

fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(p) => p.path.segments.last(),
        Type::Paren(p) => last_segment(&p.elem),
        Type::Group(g) => last_segment(&g.elem),
        _ => None,
    }
}

/// `Name<A, B>` -> `[A, B]` when the last segment is called `name`.
fn generic_args<'a>(ty: &'a Type, name: &str) -> Option<Vec<&'a Type>> {
    let seg = last_segment(ty)?;
    if seg.ident != name {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &seg.arguments else {
        return Some(Vec::new());
    };
    Some(
        args.args
            .iter()
            .filter_map(|a| match a {
                GenericArgument::Type(t) => Some(t),
                _ => None,
            })
            .collect(),
    )
}

/// A schema-producing function for `ty`, falling back to a bare object when
/// the type has no `JsonSchema` impl (autoref specialisation).
fn schema_fn(ty: &Type) -> proc_macro2::TokenStream {
    quote! {
        {
            #[allow(clippy::needless_borrow)]
            fn __shacore_schema(
                g: &mut ::shacore::api::schemars::SchemaGenerator,
            ) -> ::shacore::api::schemars::Schema {
                #[allow(unused_imports)]
                use ::shacore::api::openapi::__private::{HasSchema as _, NoSchema as _, Probe};
                (&Probe::<#ty>::new()).schema_of(g)
            }
            __shacore_schema as ::shacore::api::openapi::SchemaFn
        }
    }
}

struct Inputs {
    path: proc_macro2::TokenStream,
    query: proc_macro2::TokenStream,
    body: proc_macro2::TokenStream,
    auth: proc_macro2::TokenStream,
    multipart: bool,
}

fn analyse_inputs(item_fn: &ItemFn) -> Inputs {
    let mut path = quote! { ::shacore::api::openapi::PathDoc::None };
    let mut query = quote! { ::core::option::Option::None };
    let mut body = quote! { ::core::option::Option::None };
    let mut auth = quote! { ::shacore::api::openapi::AuthDoc::None };
    let mut multipart = false;

    for arg in &item_fn.sig.inputs {
        let FnArg::Typed(pt) = arg else { continue };
        let ty: &Type = &pt.ty;
        if let Some(a) = generic_args(ty, "Path") {
            if let Some(inner) = a.first() {
                path = if let Type::Tuple(t) = inner {
                    let fns = t.elems.iter().map(schema_fn);
                    quote! { ::shacore::api::openapi::PathDoc::Tuple(&[#(#fns),*]) }
                } else {
                    let f = schema_fn(inner);
                    quote! { ::shacore::api::openapi::PathDoc::Single(#f) }
                };
            }
        } else if let Some(a) = generic_args(ty, "Query") {
            if let Some(inner) = a.first() {
                let f = schema_fn(inner);
                query = quote! { ::core::option::Option::Some(#f) };
            }
        } else if let Some(a) = generic_args(ty, "Json") {
            if let Some(inner) = a.first() {
                let f = schema_fn(inner);
                body = quote! { ::core::option::Option::Some(#f) };
            }
        } else if last_segment(ty).is_some_and(|s| s.ident == "Multipart") {
            multipart = true;
        } else if generic_args(ty, "AuthData").is_some() {
            auth = quote! { ::shacore::api::openapi::AuthDoc::Required };
        } else if let Some(a) = generic_args(ty, "Option") {
            if a.first()
                .is_some_and(|t| generic_args(t, "AuthData").is_some())
            {
                auth = quote! { ::shacore::api::openapi::AuthDoc::Optional };
            }
        }
    }
    Inputs {
        path,
        query,
        body,
        auth,
        multipart,
    }
}

/// (response tokens, handler returns `Result`)
fn analyse_output(item_fn: &ItemFn) -> (proc_macro2::TokenStream, bool) {
    let empty = quote! { ::shacore::api::openapi::ResponseDoc::Empty };
    let raw = quote! { ::shacore::api::openapi::ResponseDoc::Raw };
    let text = quote! { ::shacore::api::openapi::ResponseDoc::Text };

    fn classify(
        ty: &Type,
        empty: &proc_macro2::TokenStream,
        raw: &proc_macro2::TokenStream,
        text: &proc_macro2::TokenStream,
    ) -> proc_macro2::TokenStream {
        use quote::ToTokens;
        if let Some(a) = generic_args(ty, "Json") {
            return match a.first() {
                Some(inner) => {
                    let f = schema_fn(inner);
                    quote! { ::shacore::api::openapi::ResponseDoc::Json(#f) }
                }
                None => raw.clone(),
            };
        }
        match ty {
            Type::Tuple(t) if t.elems.is_empty() => empty.clone(),
            Type::Tuple(t) => {
                // e.g. `(StatusCode, Json<T>)`: document the first `Json`.
                t.elems
                    .iter()
                    .find(|e| generic_args(e, "Json").is_some())
                    .map(|e| classify(e, empty, raw, text))
                    .unwrap_or_else(|| raw.clone())
            }
            Type::Reference(r) => match &*r.elem {
                Type::Path(p) if p.path.is_ident("str") => text.clone(),
                _ => raw.clone(),
            },
            _ => {
                let name = ty.to_token_stream().to_string().replace(' ', "");
                match name.as_str() {
                    "String" | "std::string::String" => text.clone(),
                    "StatusCode" | "http::StatusCode" | "axum::http::StatusCode" => empty.clone(),
                    _ => raw.clone(),
                }
            }
        }
    }

    match &item_fn.sig.output {
        ReturnType::Default => (empty, false),
        ReturnType::Type(_, ty) => {
            if let Some(a) = generic_args(ty, "Result") {
                match a.first() {
                    Some(ok) => (classify(ok, &empty, &raw, &text), true),
                    None => (raw, true),
                }
            } else {
                (classify(ty, &empty, &raw, &text), false)
            }
        }
    }
}

/// The handler's `///` doc comment, as plain text.
fn doc_text(item_fn: &ItemFn) -> String {
    let mut lines = Vec::new();
    for attr in &item_fn.attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
            {
                let v = s.value();
                lines.push(v.strip_prefix(' ').unwrap_or(&v).to_string());
            }
        }
    }
    lines.join("\n")
}

/// Expand a `#[shacore::api(...)]` invocation.
///
/// `attr` holds the macro's arguments (e.g. `method = GET, path =
/// "/hello/:name"`); `item` holds the annotated function itself.
///
/// The macro is additive: it always emits the original function
/// unchanged, plus two new items alongside it — a hidden registration
/// function and an `inventory::submit!` block. It never transforms the
/// annotated function's signature or body.
pub fn expand(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as EndpointArgs);
    let item_fn = parse_macro_input!(item as ItemFn);

    let axum_fn = match method_to_axum_fn(&args.method) {
        Ok(f) => f,
        Err(e) => return e.to_compile_error().into(),
    };

    let fn_name = &item_fn.sig.ident;
    let path_lit = &args.path;
    let method_str = args.method.to_string().to_ascii_uppercase();
    let register_fn_name = format_ident!("__shacore_register_{}", fn_name);

    let inputs = analyse_inputs(&item_fn);
    let (response, fallible) = analyse_output(&item_fn);
    let docs = doc_text(&item_fn);
    let operation_id = fn_name.to_string();
    let status: u16 = match &args.status {
        Some(lit) => match lit.base10_parse::<u16>() {
            Ok(v) if (100..600).contains(&v) => v,
            _ => {
                return syn::Error::new(
                    lit.span(),
                    "`status` must be an HTTP status code (100-599)",
                )
                .to_compile_error()
                .into()
            }
        },
        None => 200,
    };
    let public = args.public;
    let roles: Vec<&LitStr> = args.roles.iter().collect();
    // Documentation of the auth requirement: a private route always needs
    // credentials; a public one only "optionally" when its handler asks for
    // `Option<AuthData<_>>`.
    let auth_doc_final = if !public {
        quote! { ::shacore::api::openapi::AuthDoc::Required }
    } else if inputs.auth.to_string().contains("Optional") {
        quote! { ::shacore::api::openapi::AuthDoc::Optional }
    } else {
        quote! { ::shacore::api::openapi::AuthDoc::None }
    };
    let guard_fn_name = format_ident!("__shacore_guard_{}", fn_name);
    let route_expr = if public {
        quote! { ::shacore::api::axum::routing::#axum_fn(#fn_name) }
    } else {
        quote! {
            ::shacore::api::axum::routing::#axum_fn(#fn_name)
                .layer(::shacore::api::axum::middleware::from_fn(#guard_fn_name))
        }
    };
    let guard_item = if public {
        quote! {}
    } else {
        quote! {
            // Hidden, generated: the check every private route runs before
            // its handler (authenticated? has one of the roles?).
            #[doc(hidden)]
            #[allow(non_snake_case)]
            async fn #guard_fn_name(
                req: ::shacore::api::axum::extract::Request,
                next: ::shacore::api::axum::middleware::Next,
            ) -> ::shacore::api::axum::response::Response {
                ::shacore::api::auth::guard(&[#(#roles),*], req, next).await
            }
        }
    };
    let (path_doc, query_doc, body_doc, multipart_doc) =
        (&inputs.path, &inputs.query, &inputs.body, inputs.multipart);

    let expanded = quote! {
        #item_fn

        // Hidden, generated: attaches this one route onto a router. Kept
        // as a plain `fn(Router) -> Router` (not a closure or generic) so
        // it can be stored as a function pointer in `RouteMeta` without
        // boxing — see `shacore_api::router::RouteMeta::register`.
        #[doc(hidden)]
        #[allow(non_snake_case)]
        fn #register_fn_name(
            router: ::shacore::api::axum::Router,
        ) -> ::shacore::api::axum::Router {
            router.route(#path_lit, #route_expr)
        }

        #guard_item

        // Registers the route above so `shacore_api::router::build` picks
        // it up automatically — no manual `.route(...)` call needed
        // anywhere in application code.
        ::shacore::api::inventory::submit! {
            ::shacore::api::router::RouteMeta {
                method: #method_str,
                path: #path_lit,
                register: #register_fn_name,
                module: ::core::module_path!(),
                doc: ::shacore::api::openapi::OperationDoc {
                    operation_id: #operation_id,
                    docs: #docs,
                    path: #path_doc,
                    query: #query_doc,
                    body: #body_doc,
                    multipart: #multipart_doc,
                    response: #response,
                    status: #status,
                    fallible: #fallible,
                    auth: #auth_doc_final,
                    roles: &[#(#roles),*],
                },
                public: #public,
            }
        }
    };

    TokenStream::from(expanded)
}
