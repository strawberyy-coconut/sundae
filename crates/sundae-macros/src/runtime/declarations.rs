use proc_macro2::TokenStream;
use quote::quote;

use super::model::RuntimeModel;
use super::view::route_pattern_with_fields;
use crate::validate::FieldType;

pub(super) fn expand(model: &RuntimeModel<'_>) -> TokenStream {
    let facade = model.facade;
    let layouts = model.layouts;
    let routes = model.routes;
    let layout_variants = &model.layout_variants;
    let layout_tys = &model.layout_tys;
    let layout_msg_tys = &model.layout_msg_tys;
    let layout_owner_names = &model.layout_owner_names;
    let layout_depths = &model.layout_depths;
    let page_variants = &model.page_variants;
    let page_tys = &model.page_tys;
    let page_msg_tys = &model.page_msg_tys;
    let upstream_variants = &model.upstream_variants;
    let shared_message_ty = &model.shared_message_ty;
    let root_name = &model.root_name;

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
    let from_shared_impl = model.root.as_ref().map(|_| {
        quote! {
            impl ::core::convert::From<#shared_message_ty> for AppUpstream {
                fn from(__message: #shared_message_ty) -> Self {
                    Self::Shared(__message)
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

    let upstream_rank_arms = layouts
        .iter()
        .enumerate()
        .map(|(index, layout)| {
            let variant = &layout.variant;
            let depth = layout_depths[index];
            quote!(AppUpstream::#variant(_) => #depth)
        })
        .chain(
            model
                .root
                .as_ref()
                .map(|_| quote!(AppUpstream::Shared(_) => 0u32)),
        );
    let upstream_name_arms = layouts
        .iter()
        .enumerate()
        .map(|(index, layout)| {
            let variant = &layout.variant;
            let name = &layout_owner_names[index];
            quote!(AppUpstream::#variant(_) => #name)
        })
        .chain(
            model
                .root
                .as_ref()
                .map(|_| quote!(AppUpstream::Shared(_) => #root_name)),
        );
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

    let no_shared_message = if model.root.is_none() {
        quote! {
            #[allow(dead_code)]
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum __NoSharedMessage {}
        }
    } else {
        TokenStream::new()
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
    let chain_arms = routes.iter().map(|route| {
        let pattern = route_pattern_with_fields(route);
        let layout_keys = route.layout_chain.iter().map(|key| {
            let node_id = key.node_id;
            let captures = if key.captures.is_empty() {
                quote!(::std::iter::empty::<#facade::__private::Capture>())
            } else {
                let captures = key.captures.iter().map(|name| {
                    let ident = crate::naming::capture_ident(name, proc_macro2::Span::call_site())
                        .expect("validated capture name");
                    let name = name.as_str();
                    quote!(#facade::__private::Capture::new(#name, #ident.to_string()))
                });
                quote!([#(#captures),*])
            };
            quote! {
                #facade::__private::InstanceKey::new(
                    #facade::__private::NodeId::new(#node_id),
                    #captures,
                )
            }
        });
        let layouts = if route.layout_chain.is_empty() {
            quote!(::std::iter::empty::<#facade::__private::InstanceKey>())
        } else {
            quote!([#(#layout_keys),*])
        };
        let node_id = route.page_key.node_id;
        let page_captures = if route.page_key.captures.is_empty() {
            quote!(::std::iter::empty::<#facade::__private::Capture>())
        } else {
            let captures = route.page_key.captures.iter().map(|name| {
                let ident = crate::naming::capture_ident(name, proc_macro2::Span::call_site())
                    .expect("validated capture name");
                let name = name.as_str();
                quote!(#facade::__private::Capture::new(#name, #ident.to_string()))
            });
            quote!([#(#captures),*])
        };
        let page_key = quote! {
            #facade::__private::InstanceKey::new(
                #facade::__private::NodeId::new(#node_id),
                #page_captures,
            )
        };
        quote!(#pattern => #facade::__private::RouteChain::new(#layouts, #page_key))
    });
    let guard_arms = routes.iter().map(|route| {
        let variant = &route.variant;
        let pattern = if route.fields.is_empty() {
            quote!(Route::#variant)
        } else {
            quote!(Route::#variant { .. })
        };
        if route.guards.is_empty() {
            quote!(#pattern => &[])
        } else {
            let guards = route.guards.iter().map(String::as_str);
            quote!(#pattern => &[#(#guards),*])
        }
    });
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
        #no_shared_message

        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum AppUpstream {
            #(#upstream_variants),*
        }

        #(#from_layout_impls)*
        #from_shared_impl

        impl #facade::UpstreamTarget for AppUpstream {
            fn target_rank(&self) -> u32 {
                #upstream_rank_match
            }

            fn target_name(&self) -> &'static str {
                #upstream_name_match
            }
        }

        #[allow(dead_code)]
        pub enum __AnyLayout {
            #(#layout_variants(#layout_tys)),*
        }

        #[allow(dead_code)]
        pub enum __AnyPage {
            #(#page_variants(#page_tys)),*
        }

        #[allow(dead_code)]
        pub enum __PageMessage {
            #(#page_variants(#page_msg_tys)),*
        }

        #[allow(dead_code)]
        pub enum __LayoutMessage {
            #(#layout_variants(#layout_msg_tys)),*
        }

        #(#from_page_wrapper_impls)*
        #(#from_layout_wrapper_impls)*

        /// The app-level message: UI wrapper messages plus addressed task results.
        pub type AppMessage = #facade::__private::RoutedMessage<
            RootMessage,
            __PageMessage,
            __LayoutMessage,
            #shared_message_ty,
        >;

        impl ::core::convert::From<RootMessage> for AppMessage {
            fn from(message: RootMessage) -> Self {
                Self::Ui(message)
            }
        }

        impl ::core::convert::From<#shared_message_ty> for AppMessage {
            fn from(message: #shared_message_ty) -> Self {
                Self::Shared(message)
            }
        }

        /// The concrete command type for this route table.
        pub type Cmd<M> = #facade::Cmd<M, AppUpstream, Route>;

        impl #facade::__private::AppRoute for Route {
            fn path(&self) -> ::std::string::String {
                Route::path(self)
            }

            fn chain(&self) -> #facade::__private::RouteChain {
                match self {
                    #(#chain_arms),*
                }
            }

            fn guards(&self) -> &'static [&'static str] {
                match self {
                    #(#guard_arms),*
                }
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
