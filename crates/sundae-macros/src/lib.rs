mod ast;
mod contract;
mod expand;
mod naming;
mod runtime;
mod validate;

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;

/// Declare an application's complete route table.
///
/// The table is validated during macro expansion with the same path grammar
/// and matchit router used at runtime. Expansion generates the closed `Route`
/// value type, typed matcher, instance chains, guards, message wrappers, and
/// the headless app runtime inside a hidden module, re-exporting only `Route`,
/// `App`, `AppMessage`, and the concrete `Cmd` alias.
#[proc_macro]
pub fn routes(input: TokenStream) -> TokenStream {
    let input = TokenStream2::from(input);
    match expand_routes(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_routes(input: TokenStream2) -> syn::Result<TokenStream2> {
    let parsed: ast::RoutesInput = syn::parse2(input)?;
    let facade = facade_path()?;
    let table = validate::validate(parsed, &facade)?;
    Ok(expand::expand(&table, &facade))
}

/// Declare the lifecycle methods of a page type.
///
/// Annotate the inherent `impl Page` block containing `init`, `update`, `view`,
/// and `subscriptions`. The macro emits the contract impls `routes!` needs.
#[proc_macro_attribute]
pub fn page(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand_contract(
        contract::Kind::Page,
        TokenStream2::from(attr),
        TokenStream2::from(item),
    )
}

/// Declare the lifecycle methods of a layout type.
///
/// Annotate the inherent `impl Layout` block containing `init`, `update`,
/// `view`, and `subscriptions`; the type must also implement `LayoutOwner`.
#[proc_macro_attribute]
pub fn layout(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand_contract(
        contract::Kind::Layout,
        TokenStream2::from(attr),
        TokenStream2::from(item),
    )
}

fn expand_contract(kind: contract::Kind, attr: TokenStream2, item: TokenStream2) -> TokenStream {
    let result = facade_path().and_then(|facade| contract::expand(kind, attr, item, &facade));
    match result {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn facade_path() -> syn::Result<TokenStream2> {
    match proc_macro_crate::crate_name("sundae") {
        Ok(proc_macro_crate::FoundCrate::Itself) => Ok(quote!(::sundae)),
        Ok(proc_macro_crate::FoundCrate::Name(name)) => {
            let ident = syn::Ident::new(&name.replace('-', "_"), Span::call_site());
            Ok(quote!(::#ident))
        }
        Err(_) => Err(syn::Error::new(
            Span::call_site(),
            "could not find the `sundae` crate in Cargo.toml; add it as a dependency",
        )),
    }
}
