use proc_macro2::TokenStream;
use quote::quote;

use super::model::RuntimeModel;
use super::view::route_pattern_with_fields;
use crate::validate::FieldType;

pub(super) fn expand(model: &RuntimeModel<'_>) -> TokenStream {
    let facade = model.facade;
    let layouts = model.layouts;
    let routes = model.routes;
    let domains = model.domains;
    let layout_variants = &model.layout_variants;
    let layout_tys = &model.layout_tys;
    let layout_msg_tys = &model.layout_msg_tys;
    let layout_owner_names = &model.layout_owner_names;
    let layout_depths = &model.layout_depths;
    let page_variants = &model.page_variants;
    let page_tys = &model.page_tys;
    let page_msg_tys = &model.page_msg_tys;
    let domain_variants = &model.domain_variants;
    let domain_msg_tys = &model.domain_msg_tys;
    let domain_names = &model.domain_names;
    let upstream_variants = &model.upstream_variants;

    let message_type_impls = model.message_types.iter().map(|ty| {
        quote! {
            impl #facade::OwnerMessage for #ty {
                type Upstream = AppUpstream;
                type Route = Route;
            }
        }
    });

    let from_layout_impls = layouts.iter().map(|layout| {
        let variant = &layout.variant;
        let msg_ty = &layout.layout_msg_ty;
        quote! {
            impl ::core::convert::From<#msg_ty> for AppUpstream {
                fn from(__message: #msg_ty) -> Self {
                    Self::#variant(__message)
                }
            }
        }
    });
    let from_domain_impls = domains.iter().map(|domain| {
        let variant = &domain.variant;
        let msg_ty = &domain.message_ty;
        quote! {
            impl ::core::convert::From<#msg_ty> for AppUpstream {
                fn from(__message: #msg_ty) -> Self {
                    Self::#variant(__message)
                }
            }
        }
    });
    let from_page_wrapper_impls =
        page_variants
            .iter()
            .zip(page_msg_tys.iter())
            .map(|(variant, msg_ty)| {
                quote! {
                    impl ::core::convert::From<#msg_ty> for __PageMessage {
                        fn from(__message: #msg_ty) -> Self {
                            Self::#variant(__message)
                        }
                    }
                }
            });
    let from_layout_wrapper_impls =
        layout_variants
            .iter()
            .zip(layout_msg_tys.iter())
            .map(|(variant, msg_ty)| {
                quote! {
                    impl ::core::convert::From<#msg_ty> for __LayoutMessage {
                        fn from(__message: #msg_ty) -> Self {
                            Self::#variant(__message)
                        }
                    }
                }
            });
    let from_shared_impls =
        domain_variants
            .iter()
            .zip(domain_msg_tys.iter())
            .map(|(variant, msg_ty)| {
                quote! {
                    impl ::core::convert::From<#msg_ty> for SharedMessage {
                        fn from(__message: #msg_ty) -> Self {
                            Self::#variant(__message)
                        }
                    }
                }
            });

    let upstream_rank_arms = layouts
        .iter()
        .enumerate()
        .map(|(index, layout)| {
            let variant = &layout.variant;
            let depth = layout_depths[index];
            quote!(AppUpstream::#variant(_) => #depth)
        })
        .chain(domains.iter().map(|domain| {
            let variant = &domain.variant;
            quote!(AppUpstream::#variant(_) => 0u32)
        }));
    let upstream_name_arms = layouts
        .iter()
        .enumerate()
        .map(|(index, layout)| {
            let variant = &layout.variant;
            let name = &layout_owner_names[index];
            quote!(AppUpstream::#variant(_) => #name)
        })
        .chain(domains.iter().enumerate().map(|(index, domain)| {
            let variant = &domain.variant;
            let name = &domain_names[index];
            quote!(AppUpstream::#variant(_) => #name)
        }));
    let upstream_rank_match = if upstream_variants.is_empty() {
        quote!(match *self {})
    } else {
        quote! {
            match self {
                #(#upstream_rank_arms),*
            }
        }
    };
    let upstream_name_match = if upstream_variants.is_empty() {
        quote!(match *self {})
    } else {
        quote! {
            match self {
                #(#upstream_name_arms),*
            }
        }
    };

    let domain_message_enum = if domains.is_empty() {
        quote! {
            #[doc(hidden)]
            #[allow(dead_code)]
            pub enum SharedMessage {}
        }
    } else {
        quote! {
            #[doc(hidden)]
            #[allow(dead_code)]
            pub enum SharedMessage {
                #(#domain_variants(#domain_msg_tys)),*
            }
        }
    };

    let captures_arms = routes.iter().map(|route| {
        let pattern = route_pattern_with_fields(route);
        let values = route.fields.iter().map(|field| {
            let ident = &field.ident;
            quote!(#ident.to_string())
        });
        quote!(#pattern => ::std::vec![#(#values),*])
    });
    let tail_arms = routes.iter().map(tail_arms_for_route);

    let has_layout_impls = layouts.iter().map(|layout| {
        let variant = &layout.variant;
        let layout_ty = &layout.layout_ty;
        let owner_name = &layout.owner_name;
        quote! {
            impl #facade::__private::LayoutLookup<__SundaeAppSpec> for #layout_ty {
                const OWNER_NAME: &'static str = #owner_name;

                fn lookup(__layouts: &[__AnyLayout]) -> ::core::option::Option<&Self> {
                    __layouts.iter().find_map(|__layout| match __layout {
                        __AnyLayout::#variant(__inner) => ::core::option::Option::Some(__inner),
                        _ => ::core::option::Option::None,
                    })
                }
            }
        }
    });

    quote! {
        #(#message_type_impls)*

        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum AppUpstream {
            #(#upstream_variants),*
        }

        #(#from_layout_impls)*
        #(#from_domain_impls)*

        impl #facade::UpstreamTarget for AppUpstream {
            fn target_rank(&self) -> u32 {
                #upstream_rank_match
            }

            fn target_name(&self) -> &'static str {
                #upstream_name_match
            }
        }

        #[doc(hidden)]
        #[allow(dead_code)]
        pub enum __AnyLayout {
            #(#layout_variants(#layout_tys)),*
        }

        #[doc(hidden)]
        #[allow(dead_code)]
        pub enum __AnyPage {
            #(#page_variants(#page_tys)),*
        }

        #[doc(hidden)]
        #[allow(dead_code)]
        pub enum __PageMessage {
            #(#page_variants(#page_msg_tys)),*
        }

        #[doc(hidden)]
        #[allow(dead_code)]
        pub enum __LayoutMessage {
            #(#layout_variants(#layout_msg_tys)),*
        }

        #domain_message_enum

        #(#from_page_wrapper_impls)*
        #(#from_layout_wrapper_impls)*
        #(#from_shared_impls)*

        impl #facade::OwnerMessage for RootMessage {
            type Upstream = AppUpstream;
            type Route = Route;
        }

        impl #facade::OwnerMessage for __PageMessage {
            type Upstream = AppUpstream;
            type Route = Route;
        }

        impl #facade::OwnerMessage for __LayoutMessage {
            type Upstream = AppUpstream;
            type Route = Route;
        }

        impl #facade::OwnerMessage for SharedMessage {
            type Upstream = AppUpstream;
            type Route = Route;
        }

        /// The app-level message: UI wrapper messages plus instance-addressed task results.
        pub type AppMessage = #facade::__private::RoutedMessage<
            RootMessage,
            __PageMessage,
            __LayoutMessage,
            SharedMessage,
        >;

        impl ::core::convert::From<RootMessage> for AppMessage {
            fn from(message: RootMessage) -> Self {
                Self::Root(message)
            }
        }

        impl ::core::convert::From<SharedMessage> for AppMessage {
            fn from(message: SharedMessage) -> Self {
                Self::Domain(message)
            }
        }

        impl #facade::__private::AppRoute for Route {
            fn path(&self) -> ::std::string::String {
                Route::path(self)
            }

            fn chain(&self) -> #facade::__private::RouteChain {
                Route::chain(self)
            }

            fn capture_values(&self) -> ::std::vec::Vec<::std::string::String> {
                match self {
                    #(#captures_arms),*
                }
            }

            fn path_tail(&self) -> ::core::option::Option<#facade::PathTail> {
                match self {
                    #(#tail_arms),*
                }
            }
        }

        impl #facade::__private::RouteTable<Route> for Routes {
            fn at(&self, target: &str) -> ::core::result::Result<Route, #facade::__private::MatchError> {
                Routes::at(self, target)
            }
        }

        #(#has_layout_impls)*
    }
}

fn tail_arms_for_route(route: &crate::validate::RouteInfo) -> TokenStream {
    let variant = &route.variant;
    let wildcard = route
        .fields
        .iter()
        .find(|field| matches!(field.ty, FieldType::PathTail));
    if let Some(field) = wildcard {
        let ident = &field.ident;
        quote!(Route::#variant { #ident, .. } => ::core::option::Option::Some(#ident.clone()))
    } else if route.fields.is_empty() {
        quote!(Route::#variant => ::core::option::Option::None)
    } else {
        quote!(Route::#variant { .. } => ::core::option::Option::None)
    }
}
