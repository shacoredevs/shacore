//! `#[shacore::main]` and `#[shacore::test]`.
//!
//! Both turn an `async fn` into an ordinary synchronous function that
//! hands the original body to shacore's runtime (see
//! `shacore_core::runtime`). The generated code only names `::shacore::...`
//! paths, so the application needs no direct `tokio` dependency.

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

fn check(item: &ItemFn, what: &str) -> Result<(), syn::Error> {
    if item.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            item.sig.fn_token,
            format!("`#[shacore::{what}]` must be applied to an `async fn`"),
        ));
    }
    if !item.sig.inputs.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.sig.inputs,
            format!("`#[shacore::{what}]` functions take no arguments"),
        ));
    }
    if !item.sig.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.sig.generics,
            format!("`#[shacore::{what}]` functions cannot be generic"),
        ));
    }
    Ok(())
}

/// Shared expansion: `runner` is the `::shacore::core::runtime::*` function.
fn expand(attr: TokenStream, item: TokenStream, what: &str, test_attr: bool) -> TokenStream {
    let mut item = parse_macro_input!(item as ItemFn);
    if !attr.is_empty() {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`#[shacore::{what}]` takes no arguments"),
        )
        .to_compile_error()
        .into();
    }
    if let Err(e) = check(&item, what) {
        return e.to_compile_error().into();
    }
    let runner = if test_attr {
        quote!(::shacore::core::runtime::block_on_test)
    } else {
        quote!(::shacore::core::runtime::block_on)
    };
    let body = item.block;
    item.sig.asyncness = None;
    // The generated block returns whatever the original body returned, so
    // `?` and early `return`s keep working, including `Result` mains.
    item.block = syn::parse_quote!({
        #runner(async move #body)
    });
    let test_marker = if test_attr {
        quote!(#[::core::prelude::v1::test])
    } else {
        quote!()
    };
    quote!(#test_marker #item).into()
}

pub fn expand_main(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(attr, item, "main", false)
}

pub fn expand_test(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(attr, item, "test", true)
}
