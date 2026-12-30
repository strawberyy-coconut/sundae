mod asset;
mod ast;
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
/// and matchit router used at runtime. Expansion produces the closed `Route`
/// value type, typed `Routes` matcher, reverse routing, instance chains,
/// guard names, and closed layout/page message wrappers.
#[proc_macro]
pub fn routes(input: TokenStream) -> TokenStream {
    let input = TokenStream2::from(input);
    match expand_routes(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Declare a logical asset with compile-time metadata.
///
/// The path is root-relative against the application manifest directory. The
/// macro validates readability at compile time, hashes the content, parses
/// intrinsic image dimensions where known, and emits an `Asset` descriptor
/// carrying the bytes for target resolution.
#[proc_macro]
pub fn asset(input: TokenStream) -> TokenStream {
    let input = TokenStream2::from(input);
    let result = facade_path().and_then(|facade| asset::expand_asset(input, &facade));
    match result {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_routes(input: TokenStream2) -> syn::Result<TokenStream2> {
    let parsed: ast::RoutesInput = syn::parse2(input)?;
    let table = validate::validate(parsed)?;
    let facade = facade_path()?;
    Ok(expand::expand(&table, &facade))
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
