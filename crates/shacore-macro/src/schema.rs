//! AST parser and code generator for the `#[shacore::service]`
//! attribute macro (see [`crate::service`] for the public-facing
//! documentation and usage syntax).

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::{
    parse::{Parse, ParseStream},
    parse_macro_input, ItemMod, LitStr, Result, Token,
};

/// Parsed arguments of `#[shacore::service(name = "...")]`.
struct ServiceModArgs {
    /// The service's name, used to group its routes under a shared
    /// OpenAPI tag and in generated logs/traces.
    name: LitStr,
}

impl Parse for ServiceModArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let key: syn::Ident = input.parse().map_err(|_| {
            syn::Error::new(
                Span::call_site(),
                "`#[shacore::service]` requires a `name = \"...\"` argument",
            )
        })?;
        if key != "name" {
            return Err(syn::Error::new(
                key.span(),
                format!("unknown `#[shacore::service]` argument `{key}`; expected `name`"),
            ));
        }
        input.parse::<Token![=]>()?;
        let name: LitStr = input.parse()?;
        Ok(ServiceModArgs { name })
    }
}

/// Expand a `#[shacore::service(...)]` invocation.
///
/// `attr` holds the macro's arguments (e.g. `name = "hello"`); `item`
/// holds the annotated module itself.
///
/// # What it does
///
/// Validates its arguments, injects a `pub(crate) const
/// __SHACORE_SERVICE_NAME` into the module, and registers the module so
/// every `#[shacore::api]` inside it (including nested modules) is
/// tagged with the service name in the generated OpenAPI spec and SDK.
/// The endpoint macro records `module_path!()` and this macro registers
/// the same `module_path!()`, so no cross-macro communication is needed.
/// Requires an inline module (`mod foo { ... }`).
pub fn expand_service(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as ServiceModArgs);
    let mut item_mod = parse_macro_input!(item as ItemMod);
    let name_lit = &args.name;

    // Inject `pub(crate) const __SHACORE_SERVICE_NAME: &str = "...";` as
    // the first item in the module's content, if it has inline content
    // (`mod foo { ... }` rather than `mod foo;` pointing at another file).
    if let Some((_, items)) = item_mod.content.as_mut() {
        let const_item: syn::Item = syn::parse_quote! {
            #[doc(hidden)]
            #[allow(dead_code)]
            pub(crate) const __SHACORE_SERVICE_NAME: &str = #name_lit;
        };
        items.insert(0, const_item);
        // Registers the module so endpoints defined in it (or in nested
        // modules) are tagged with the service name in the OpenAPI spec.
        // `module_path!()` evaluates to this module's path both here and in
        // the endpoints' own expansions, which is how they are matched up.
        let register: syn::Item = syn::parse_quote! {
            ::shacore::api::inventory::submit! {
                ::shacore::api::openapi::ServiceMeta {
                    module: ::core::module_path!(),
                    name: #name_lit,
                }
            }
        };
        items.insert(1, register);
    } else {
        return syn::Error::new(
            Span::call_site(),
            "`#[shacore::service]` requires an inline module (`mod foo { ... }`), \
             not a file module (`mod foo;`)",
        )
        .to_compile_error()
        .into();
    }

    TokenStream::from(quote! { #item_mod })
}
