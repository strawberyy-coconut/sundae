use std::collections::BTreeMap;

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::naming;
use crate::validate::{DomainInfo, LayoutInfo, MsgChild, RouteInfo, Table};

pub(super) struct RuntimeModel<'a> {
    pub facade: &'a TokenStream,
    pub shared_ty: &'a syn::Type,
    pub layouts: &'a [LayoutInfo],
    pub routes: &'a [RouteInfo],
    pub domains: &'a [DomainInfo],
    pub root_children: &'a [MsgChild],

    pub layout_variants: Vec<&'a Ident>,
    pub layout_tys: Vec<&'a syn::Path>,
    pub layout_msg_tys: Vec<&'a syn::Path>,
    pub layout_update_fns: Vec<syn::Path>,
    pub layout_init_fns: Vec<syn::Path>,
    pub layout_subscription_fns: Vec<syn::Path>,
    pub layout_owner_names: Vec<&'a str>,
    pub layout_depths: Vec<u32>,
    pub layout_accessors: Vec<Ident>,

    pub page_variants: Vec<&'a Ident>,
    pub page_tys: Vec<&'a syn::Path>,
    pub page_msg_tys: Vec<&'a syn::Path>,
    pub page_update_fns: Vec<syn::Path>,
    pub page_init_fns: Vec<syn::Path>,
    pub page_subscription_fns: Vec<syn::Path>,
    pub page_owner_names: Vec<String>,
    pub page_accessors: Vec<Ident>,

    pub domain_variants: Vec<&'a Ident>,
    pub domain_msg_tys: Vec<&'a syn::Path>,
    pub domain_names: Vec<&'a str>,

    pub message_types: Vec<syn::Path>,
    pub owner_chain_literals: Vec<String>,
    pub upstream_variants: Vec<TokenStream>,
}

impl<'a> RuntimeModel<'a> {
    pub(super) fn new(table: &'a Table, facade: &'a TokenStream) -> Self {
        let shared_ty = table
            .shared
            .as_ref()
            .expect("runtime expansion requires shared state");
        let layouts = &table.layouts;
        let routes = &table.routes;
        let domains = &table.domains;

        let layout_variants: Vec<&Ident> = layouts.iter().map(|layout| &layout.variant).collect();
        let layout_tys: Vec<&syn::Path> = layouts.iter().map(|layout| &layout.layout_ty).collect();
        let layout_msg_tys: Vec<&syn::Path> =
            layouts.iter().map(|layout| &layout.layout_msg_ty).collect();
        let layout_update_fns: Vec<syn::Path> = layouts
            .iter()
            .map(|layout| naming::append_path(&layout.layout_module, "update"))
            .collect();
        let layout_init_fns: Vec<syn::Path> = layouts
            .iter()
            .map(|layout| naming::append_path(&layout.layout_module, "init"))
            .collect();
        let layout_subscription_fns: Vec<syn::Path> = layouts
            .iter()
            .map(|layout| naming::append_path(&layout.layout_module, "subscriptions"))
            .collect();
        let layout_owner_names: Vec<&str> = layouts
            .iter()
            .map(|layout| layout.owner_name.as_str())
            .collect();
        let layout_depths: Vec<u32> = layouts.iter().map(|layout| layout.depth).collect();
        let layout_accessors: Vec<Ident> = layout_variants
            .iter()
            .map(|variant| format_ident!("layout_{}", naming::snake_case(&variant.to_string())))
            .collect();

        let page_variants: Vec<&Ident> = routes.iter().map(|route| &route.variant).collect();
        let page_tys: Vec<&syn::Path> = routes.iter().map(|route| &route.page_ty).collect();
        let page_msg_tys: Vec<&syn::Path> = routes.iter().map(|route| &route.page_msg_ty).collect();
        let page_update_fns: Vec<syn::Path> = routes
            .iter()
            .map(|route| naming::append_path(&route.page_module, "update"))
            .collect();
        let page_init_fns: Vec<syn::Path> = routes
            .iter()
            .map(|route| naming::append_path(&route.page_module, "init"))
            .collect();
        let page_subscription_fns: Vec<syn::Path> = routes
            .iter()
            .map(|route| naming::append_path(&route.page_module, "subscriptions"))
            .collect();
        let page_owner_names: Vec<String> = routes
            .iter()
            .map(|route| naming::path_to_string(&route.page_ty))
            .collect();
        let page_accessors: Vec<Ident> = page_variants
            .iter()
            .map(|variant| format_ident!("page_{}", naming::snake_case(&variant.to_string())))
            .collect();

        let domain_variants: Vec<&Ident> = domains.iter().map(|domain| &domain.variant).collect();
        let domain_msg_tys: Vec<&syn::Path> =
            domains.iter().map(|domain| &domain.message_ty).collect();
        let domain_names: Vec<&str> = domains.iter().map(|domain| domain.name.as_str()).collect();

        let upstream_variants: Vec<TokenStream> = layout_variants
            .iter()
            .zip(layout_msg_tys.iter())
            .map(|(variant, ty)| quote!(#variant(#ty)))
            .chain(
                domain_variants
                    .iter()
                    .zip(domain_msg_tys.iter())
                    .map(|(variant, ty)| quote!(#variant(#ty))),
            )
            .collect();

        // Distinct owner message types get one OwnerMessage implementation each.
        let mut message_types_by_path: BTreeMap<String, syn::Path> = BTreeMap::new();
        for ty in page_msg_tys
            .iter()
            .chain(layout_msg_tys.iter())
            .chain(domain_msg_tys.iter())
        {
            message_types_by_path
                .entry(naming::path_to_string(ty))
                .or_insert_with(|| (*ty).clone());
        }
        let message_types = message_types_by_path.into_values().collect();

        let owner_chain_literals = {
            let mut names = vec!["page".to_owned()];
            for layout in layouts.iter().rev() {
                names.push(layout.owner_name.clone());
            }
            names.extend(domains.iter().map(|domain| domain.name.clone()));
            names
        };

        Self {
            facade,
            shared_ty,
            layouts,
            routes,
            domains,
            root_children: &table.root_children,
            layout_variants,
            layout_tys,
            layout_msg_tys,
            layout_update_fns,
            layout_init_fns,
            layout_subscription_fns,
            layout_owner_names,
            layout_depths,
            layout_accessors,
            page_variants,
            page_tys,
            page_msg_tys,
            page_update_fns,
            page_init_fns,
            page_subscription_fns,
            page_owner_names,
            page_accessors,
            domain_variants,
            domain_msg_tys,
            domain_names,
            message_types,
            owner_chain_literals,
            upstream_variants,
        }
    }
}
