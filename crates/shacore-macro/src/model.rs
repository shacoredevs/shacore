//! `#[shacore::model]`: one attribute instead of three derives plus the
//! helper attributes that point them at shacore's copies of the crates.

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse::Parser, punctuated::Punctuated, Item, Token};

pub fn expand(attr: TokenStream, item: TokenStream) -> TokenStream {
    let opts = match Punctuated::<syn::Ident, Token![,]>::parse_terminated.parse(attr) {
        Ok(o) => o,
        Err(e) => return e.to_compile_error().into(),
    };
    let mut schema = true;
    for o in &opts {
        match o.to_string().as_str() {
            "no_schema" => schema = false,
            other => {
                return syn::Error::new(
                    o.span(),
                    format!("unknown `#[shacore::model]` option `{other}`; expected `no_schema`"),
                )
                .to_compile_error()
                .into()
            }
        }
    }

    let item = match syn::parse::<Item>(item) {
        Ok(i @ (Item::Struct(_) | Item::Enum(_))) => i,
        Ok(other) => {
            return syn::Error::new_spanned(
                other,
                "`#[shacore::model]` applies to a `struct` or an `enum`",
            )
            .to_compile_error()
            .into()
        }
        Err(e) => return e.to_compile_error().into(),
    };

    let schema_derive = schema.then(|| quote!(::shacore::api::schemars::JsonSchema,));
    let schema_attr = schema.then(|| quote!(#[schemars(crate = "::shacore::api::schemars")]));

    quote! {
        #[derive(
            ::shacore::serde::Serialize,
            ::shacore::serde::Deserialize,
            #schema_derive
        )]
        #[serde(crate = "::shacore::serde")]
        #schema_attr
        #item
    }
    .into()
}
