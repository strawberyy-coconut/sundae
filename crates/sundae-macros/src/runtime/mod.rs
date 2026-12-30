mod declarations;
mod model;
mod spec;
mod view;

use proc_macro2::TokenStream;

use crate::validate::Table;

pub(crate) fn expand_runtime(table: &Table, facade: &TokenStream) -> TokenStream {
    if table.shared.is_none() {
        return TokenStream::new();
    }

    let model = model::RuntimeModel::new(table, facade);
    let declarations = declarations::expand(&model);
    let spec = spec::expand(&model);

    quote::quote! {
        #declarations
        #spec
    }
}
