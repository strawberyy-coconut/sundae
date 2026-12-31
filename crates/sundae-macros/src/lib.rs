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
