use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::visit_mut::VisitMut;
use syn::{FnArg, GenericParam, ImplItem, ImplItemFn, ItemImpl, Lifetime, ReturnType, Type};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Page,
    Layout,
}

impl Kind {
    fn attribute(self) -> &'static str {
        match self {
            Self::Page => "#[sundae::page]",
            Self::Layout => "#[sundae::layout]",
        }
    }
}

struct LifetimeSubst {
    replacement: Lifetime,
    state_lifetime: Option<String>,
}

impl VisitMut for LifetimeSubst {
    fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
        let name = lifetime.ident.to_string();
        if name == "_" || self.state_lifetime.as_deref() == Some(name.as_str()) {
            *lifetime = self.replacement.clone();
        }
    }
}

fn substitute(ty: &Type, state_lifetime: Option<&str>) -> Type {
    let mut ty = ty.clone();
    let mut subst = LifetimeSubst {
        replacement: Lifetime::new("'__sundae", Span::call_site()),
        state_lifetime: state_lifetime.map(str::to_owned),
    };
    subst.visit_type_mut(&mut ty);
    ty
}

fn typed_params(func: &ImplItemFn) -> syn::Result<Vec<Type>> {
    let name = func.sig.ident.to_string();
    let mut params = Vec::new();
    for input in &func.sig.inputs {
        match input {
            FnArg::Receiver(receiver) => {
                return Err(syn::Error::new(
                    receiver.span(),
                    format!("`{name}` takes its state as an explicit parameter, not `self`"),
                ));
            }
            FnArg::Typed(typed) => params.push((*typed.ty).clone()),
        }
    }
    Ok(params)
}

fn return_type(func: &ImplItemFn) -> syn::Result<Type> {
    match &func.sig.output {
        ReturnType::Type(_, ty) => Ok((**ty).clone()),
        ReturnType::Default => Err(syn::Error::new(
            func.sig.span(),
            format!("`{}` must declare a return type", func.sig.ident),
        )),
    }
}

fn reject_generics(func: &ImplItemFn) -> syn::Result<()> {
    if !func.sig.generics.params.is_empty() {
        return Err(syn::Error::new(
            func.sig.generics.span(),
            format!("`{}` may not declare generic parameters", func.sig.ident),
        ));
    }
    if let Some(where_clause) = &func.sig.generics.where_clause {
        return Err(syn::Error::new(
            where_clause.span(),
            format!("`{}` may not declare a where clause", func.sig.ident),
        ));
    }
    Ok(())
}

struct ViewShape {
    state_lifetime: Option<String>,
    extra_params: Vec<GenericParam>,
    extra_predicates: Vec<syn::WherePredicate>,
}

fn view_shape(func: &ImplItemFn, kind: Kind) -> syn::Result<ViewShape> {
    let name = func.sig.ident.to_string();
    let mut state_lifetime = None;
    let mut extra_params = Vec::new();
    let mut extra_predicates = Vec::new();
    let mut subst = LifetimeSubst {
        replacement: Lifetime::new("'__sundae", Span::call_site()),
        state_lifetime: None,
    };
    for param in &func.sig.generics.params {
        match param {
            GenericParam::Lifetime(lifetime) => {
                if state_lifetime.is_some() {
                    return Err(syn::Error::new(
                        lifetime.span(),
                        format!("`{name}` supports at most one lifetime parameter"),
                    ));
                }
                state_lifetime = Some(lifetime.lifetime.ident.to_string());
            }
            GenericParam::Type(_) | GenericParam::Const(_) => {
                if kind == Kind::Page {
                    return Err(syn::Error::new(
                        param.span(),
                        format!(
                            "page `{name}` may not declare generic parameters; layout views may be generic over the outlet message"
                        ),
                    ));
                }
                let mut param = param.clone();
                if let Some(lifetime) = state_lifetime.as_deref() {
                    subst.state_lifetime = Some(lifetime.to_owned());
                    subst.visit_generic_param_mut(&mut param);
                }
                extra_params.push(param);
            }
        }
    }
    subst.state_lifetime = state_lifetime.clone();
    if let Some(where_clause) = &func.sig.generics.where_clause {
        for predicate in &where_clause.predicates {
            let mut predicate = predicate.clone();
            subst.visit_where_predicate_mut(&mut predicate);
            extra_predicates.push(predicate);
        }
    }
    Ok(ViewShape {
        state_lifetime,
        extra_params,
        extra_predicates,
    })
}

pub(crate) fn expand(
    kind: Kind,
    attr: TokenStream,
    item: TokenStream,
    facade: &TokenStream,
) -> syn::Result<TokenStream> {
    if !attr.is_empty() {
        return Err(syn::Error::new(
            attr.span(),
            format!("{} takes no arguments", kind.attribute()),
        ));
    }
    let item_impl: ItemImpl = syn::parse2(item)?;
    if item_impl.trait_.is_some() {
        return Err(syn::Error::new(
            item_impl.span(),
            format!(
                "{} applies to an inherent impl block, not a trait impl",
                kind.attribute()
            ),
        ));
    }
    if !item_impl.generics.params.is_empty() {
        return Err(syn::Error::new(
            item_impl.generics.span(),
            "generic impl blocks are not supported for page or layout owners",
        ));
    }
    let self_ty = (*item_impl.self_ty).clone();
    let bare_self = {
        let mut current = &self_ty;
        loop {
            match current {
                Type::Group(group) => current = &group.elem,
                Type::Paren(paren) => current = &paren.elem,
                other => break other,
            }
        }
    };
    let self_ident = match bare_self {
        Type::Path(type_path) => type_path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.clone())
            .ok_or_else(|| syn::Error::new(self_ty.span(), "owner type must be a named type"))?,
        other => {
            return Err(syn::Error::new(
                other.span(),
                "owner type must be a named type",
            ));
        }
    };
    let message_alias = format_ident!("__SundaeMessageFor{self_ident}");

    let mut init = None;
    let mut update = None;
    let mut view = None;
    let mut subscriptions = None;
    for item in &item_impl.items {
        let ImplItem::Fn(func) = item else {
            return Err(syn::Error::new(
                item.span(),
                format!(
                    "{} impl may only contain `init`, `update`, `view`, and `subscriptions` methods",
                    kind.attribute()
                ),
            ));
        };
        let name = func.sig.ident.to_string();
        let slot = match name.as_str() {
            "init" => &mut init,
            "update" => &mut update,
            "view" => &mut view,
            "subscriptions" => &mut subscriptions,
            other => {
                return Err(syn::Error::new(
                    func.sig.ident.span(),
                    format!(
                        "unsupported lifecycle method `{other}`; {} impl may only define `init`, `update`, `view`, and `subscriptions`",
                        kind.attribute()
                    ),
                ));
            }
        };
        if slot.is_some() {
            return Err(syn::Error::new(
                func.sig.ident.span(),
                format!("duplicate lifecycle method `{name}`"),
            ));
        }
        *slot = Some(func);
    }
    let missing = |name: &str| {
        syn::Error::new(
            self_ty.span(),
            format!(
                "{} impl is missing required method `{name}`",
                kind.attribute()
            ),
        )
    };
    let init = init.ok_or_else(|| missing("init"))?;
    let update = update.ok_or_else(|| missing("update"))?;
    let view = view.ok_or_else(|| missing("view"))?;
    let subscriptions = subscriptions.ok_or_else(|| missing("subscriptions"))?;

    for func in [init, update, subscriptions] {
        reject_generics(func)?;
    }

    typed_params(init)?;
    let update_params = typed_params(update)?;
    if update_params.len() < 2 {
        return Err(syn::Error::new(
            update.sig.span(),
            "`update` must take the state, the message, and any extractors",
        ));
    }
    let update_extractors = &update_params[2..];
    let update_message_ty = update_params[1].clone();
    let update_return = return_type(update)?;

    let view_params = typed_params(view)?;
    if view_params.is_empty() {
        return Err(syn::Error::new(
            view.sig.span(),
            "`view` must take the state",
        ));
    }
    let view_shape = view_shape(view, kind)?;
    let view_state_lifetime = view_shape.state_lifetime.as_deref();
    let view_return = substitute(&return_type(view)?, view_state_lifetime);

    let (view_extractors, outlet) = match kind {
        Kind::Page => (view_params[1..].to_vec(), None),
        Kind::Layout => {
            if view_params.len() < 2 {
                return Err(syn::Error::new(
                    view.sig.span(),
                    "layout `view` must take the state, any extractors, and the outlet as its final parameter",
                ));
            }
            let outlet = view_params[view_params.len() - 1].clone();
            (
                view_params[1..view_params.len() - 1].to_vec(),
                Some(substitute(&outlet, view_state_lifetime)),
            )
        }
    };

    let subscription_params = typed_params(subscriptions)?;
    if subscription_params.is_empty() {
        return Err(syn::Error::new(
            subscriptions.sig.span(),
            "`subscriptions` must take the state",
        ));
    }
    let subscription_extractors = &subscription_params[1..];

    let init_extractors: Vec<Type> = init
        .sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Typed(typed) => Some(substitute(&typed.ty, None)),
            FnArg::Receiver(_) => None,
        })
        .collect();
    let update_extractors: Vec<Type> = update_extractors
        .iter()
        .map(|ty| substitute(ty, None))
        .collect();
    let subscription_extractors: Vec<Type> = subscription_extractors
        .iter()
        .map(|ty| substitute(ty, None))
        .collect();
    let view_extractors: Vec<Type> = view_extractors
        .iter()
        .map(|ty| substitute(ty, view_state_lifetime))
        .collect();

    let extra_params = &view_shape.extra_params;
    let extra_param_tokens = if extra_params.is_empty() {
        quote!()
    } else {
        quote!(, #(#extra_params),*)
    };
    let extra_predicates = &view_shape.extra_predicates;

    let extract = |types: &[Type]| -> Vec<TokenStream> {
        types
            .iter()
            .map(|ty| {
                quote_spanned! {ty.span()=>
                    <#ty as #facade::__private::Extractor<'__sundae, C>>::extract(ctx)
                }
            })
            .collect()
    };
    let where_for = |types: &[Type]| -> TokenStream {
        let bounds = types.iter().map(|ty| {
            quote_spanned! {ty.span()=>
                #ty: #facade::__private::Extractor<'__sundae, C>
            }
        });
        if types.is_empty() {
            quote!()
        } else {
            quote!(where #(#bounds),*)
        }
    };
    let page_path = quote!(#facade::__private::Page);
    let layout_path = quote!(#facade::__private::Layout);
    let owner_message = match kind {
        Kind::Page => quote!(<Self as #page_path>::Message),
        Kind::Layout => quote!(<Self as #facade::LayoutOwner>::Message),
    };
    let (upstream, route) = match kind {
        Kind::Page => (
            quote!(<Self as #page_path>::Upstream),
            quote!(<Self as #page_path>::Route),
        ),
        Kind::Layout => (
            quote!(<Self as #layout_path>::Upstream),
            quote!(<Self as #layout_path>::Route),
        ),
    };
    let cmd_return = quote!(#facade::Cmd<#owner_message, #upstream, #route>);

    let init_extracts = extract(&init_extractors);
    let update_extracts = extract(&update_extractors);
    let view_extracts = extract(&view_extractors);
    let subscription_extracts = extract(&subscription_extractors);
    let init_where = where_for(&init_extractors);
    let update_where = where_for(&update_extractors);
    let view_where = where_for(&view_extractors);
    let subscription_where = where_for(&subscription_extractors);
    let view_where_all = match (view_extractors.is_empty(), extra_predicates.is_empty()) {
        (true, true) => quote!(),
        (false, true) => view_where,
        (true, false) => quote!(where #(#extra_predicates),*),
        (false, false) => {
            let extractor_bounds = view_where_body(&view_extractors, facade);
            quote!(where #(#extra_predicates,)* #extractor_bounds)
        }
    };

    let contract_impl = match kind {
        Kind::Page => quote! {
            impl #page_path for #self_ty {
                type Message = <#update_return as #facade::__private::CommandEnv>::Message;
                type Upstream = <#update_return as #facade::__private::CommandEnv>::Upstream;
                type Route = <#update_return as #facade::__private::CommandEnv>::Route;
            }
        },
        Kind::Layout => quote! {
            impl #layout_path for #self_ty {
                type Upstream = <#update_return as #facade::__private::CommandEnv>::Upstream;
                type Route = <#update_return as #facade::__private::CommandEnv>::Route;
            }
        },
    };

    let init_impl = match kind {
        Kind::Page => quote! {
            impl<'__sundae, C> #facade::__private::PageInit<'__sundae, C> for #self_ty
            #init_where
            {
                fn call_init(
                    ctx: &'__sundae C,
                ) -> (Self, #cmd_return) {
                    #self_ty::init(#(#init_extracts),*)
                }
            }
        },
        Kind::Layout => quote! {
            impl<'__sundae, C> #facade::__private::LayoutInit<'__sundae, C> for #self_ty
            #init_where
            {
                fn call_init(
                    ctx: &'__sundae C,
                ) -> (Self, #cmd_return) {
                    #self_ty::init(#(#init_extracts),*)
                }
            }
        },
    };
    let update_impl = match kind {
        Kind::Page => quote! {
            impl<'__sundae, C> #facade::__private::PageUpdate<'__sundae, C> for #self_ty
            #update_where
            {
                fn call_update(
                    state: &mut Self,
                    message: #owner_message,
                    ctx: &'__sundae C,
                ) -> #cmd_return {
                    #self_ty::update(state, message #(, #update_extracts)*)
                }
            }
        },
        Kind::Layout => quote! {
            impl<'__sundae, C> #facade::__private::LayoutUpdate<'__sundae, C> for #self_ty
            #update_where
            {
                fn call_update(
                    state: &mut Self,
                    message: #owner_message,
                    ctx: &'__sundae C,
                ) -> #cmd_return {
                    #self_ty::update(state, message #(, #update_extracts)*)
                }
            }
        },
    };
    let subscription_impl = match kind {
        Kind::Page => quote! {
            impl<'__sundae, C> #facade::__private::PageSubscriptions<'__sundae, C> for #self_ty
            #subscription_where
            {
                fn call_subscriptions(
                    state: &'__sundae Self,
                    ctx: &'__sundae C,
                ) -> #facade::Subscription<#owner_message> {
                    #self_ty::subscriptions(state #(, #subscription_extracts)*)
                }
            }
        },
        Kind::Layout => quote! {
            impl<'__sundae, C> #facade::__private::LayoutSubscriptions<'__sundae, C> for #self_ty
            #subscription_where
            {
                fn call_subscriptions(
                    state: &'__sundae Self,
                    ctx: &'__sundae C,
                ) -> #facade::Subscription<#owner_message> {
                    #self_ty::subscriptions(state #(, #subscription_extracts)*)
                }
            }
        },
    };
    let view_impl = match kind {
        Kind::Page => quote! {
            impl<'__sundae, C> #facade::__private::PageView<'__sundae, C> for #self_ty
            #view_where_all
            {
                type Output = #view_return;

                fn call_view(
                    state: &'__sundae Self,
                    ctx: &'__sundae C,
                ) -> Self::Output {
                    #self_ty::view(state #(, #view_extracts)*)
                }
            }
        },
        Kind::Layout => {
            let outlet = outlet.expect("layout view outlet parsed");
            quote! {
                impl<'__sundae, C #extra_param_tokens> #facade::__private::LayoutView<'__sundae, C, #outlet> for #self_ty
                #view_where_all
                {
                    type Output = #view_return;

                    fn call_view(
                        state: &'__sundae Self,
                        ctx: &'__sundae C,
                        outlet: #outlet,
                    ) -> Self::Output {
                        #self_ty::view(state #(, #view_extracts)*, outlet)
                    }
                }
            }
        }
    };

    Ok(quote! {
        #item_impl
        #[doc(hidden)]
        pub type #message_alias = #update_message_ty;
        #contract_impl
        #init_impl
        #update_impl
        #view_impl
        #subscription_impl
    })
}

fn view_where_body(types: &[Type], facade: &TokenStream) -> TokenStream {
    let bounds = types.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            #ty: #facade::__private::Extractor<'__sundae, C>
        }
    });
    quote!(#(#bounds),*)
}
