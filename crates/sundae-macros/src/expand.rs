use proc_macro2::TokenStream;
use quote::quote;

use crate::validate::{ChildPayload, FieldType, LayoutInfo, MsgChild, RouteInfo, Table};

pub(crate) fn expand(table: &Table, facade: &TokenStream) -> TokenStream {
    let route_enum = expand_route_enum(table, facade);
    let route_impl = expand_route_impl(table, facade);
    let routes_struct = expand_routes_struct(table, facade);
    let layout_items = table.layouts.iter().map(expand_layout);
    let root_message = expand_root_message(table);
    let guard_assertion = if table.guard_paths.is_empty() {
        TokenStream::new()
    } else {
        let guards = &table.guard_paths;
        quote! {
            const _: () = {
                #[allow(dead_code)]
                fn __sundae_guard_paths_must_exist() {
                    #( let _ = #guards; )*
                }
            };
        }
    };
    let runtime = crate::runtime::expand_runtime(table, facade);

    quote! {
        #[doc(hidden)]
        pub mod __sundae {
            #![allow(unreachable_code)]
            #[allow(unused_imports)]
            use super::*;

            #route_enum
            #route_impl
            #routes_struct
            #(#layout_items)*
            #root_message
            #guard_assertion
            #runtime
        }

        pub use __sundae::{App, AppMessage, Cmd, Route};
    }
}

fn route_pattern(route: &RouteInfo) -> TokenStream {
    let variant = &route.variant;
    if route.fields.is_empty() {
        quote!(Route::#variant)
    } else {
        let idents = route.fields.iter().map(|field| &field.ident);
        quote!(Route::#variant { #(#idents),* })
    }
}

fn expand_route_enum(table: &Table, facade: &TokenStream) -> TokenStream {
    let variants = table.routes.iter().map(|route| {
        let variant = &route.variant;
        if route.fields.is_empty() {
            quote!(#variant)
        } else {
            let fields = route.fields.iter().map(|field| {
                let ident = &field.ident;
                let ty = field_type_tokens(field, facade);
                quote!(#ident: #ty)
            });
            quote!(#variant { #(#fields),* })
        }
    });

    quote! {
        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Route {
            #(#variants),*
        }
    }
}

fn field_type_tokens(field: &crate::validate::RouteField, facade: &TokenStream) -> TokenStream {
    match &field.ty {
        FieldType::Typed(ty) => {
            let ty = &**ty;
            quote!(#ty)
        }
        FieldType::PathTail => quote!(#facade::PathTail),
    }
}

fn expand_route_impl(table: &Table, facade: &TokenStream) -> TokenStream {
    let path_arms = table.routes.iter().map(|route| {
        let pattern = route_pattern(route);
        let body = if route.fields.is_empty() {
            let full_path = &route.full_path;
            quote!(#full_path.to_owned())
        } else {
            let full_path = &route.full_path;
            let captures = route.fields.iter().map(|field| {
                let name = &field.name;
                let ident = &field.ident;
                quote!((#name, #ident.to_string()))
            });
            quote!({
                let __captures: ::std::vec::Vec<(&'static str, ::std::string::String)> =
                    ::std::vec![#(#captures),*];
                let __borrowed: ::std::vec::Vec<(&'static str, &str)> = __captures
                    .iter()
                    .map(|(name, value)| (*name, value.as_str()))
                    .collect();
                let __pattern = #facade::__private::Pattern::parse(#full_path)
                    .expect("routes! validated pattern");
                __pattern
                    .reverse(&__borrowed)
                    .expect("route capture values must not be empty or contain path separators")
            })
        };
        quote!(#pattern => #body)
    });

    let type_assertions = table.routes.iter().map(|route| {
        let page_ty = &route.page_ty;
        quote! {
            const _: () = {
                #[allow(dead_code)]
                fn __sundae_page_type_must_exist() {
                    let _ = ::std::marker::PhantomData::<#page_ty>;
                }
            };
        }
    });

    quote! {
        #(#type_assertions)*

        impl Route {
            pub fn path(&self) -> ::std::string::String {
                match self {
                    #(#path_arms),*
                }
            }

            /// Parse a location target into a typed navigation target.
            ///
            /// The path is matched against the generated route table,
            /// captures are decoded with their declared types, and the raw
            /// query and fragment are preserved on the returned
            /// [`sundae::NavTarget`].
            pub fn parse_target(
                target: &str,
            ) -> ::std::result::Result<#facade::NavTarget<Route>, #facade::MatchError> {
                let route = Routes::new().at(target)?;
                let split = #facade::split_target(target);
                let mut parsed = #facade::NavTarget::new(route);
                if let ::core::option::Option::Some(query) = split.query {
                    parsed = parsed.with_query(query);
                }
                if let ::core::option::Option::Some(fragment) = split.fragment {
                    parsed = parsed.with_fragment(fragment);
                }
                ::core::result::Result::Ok(parsed)
            }
        }
    }
}

fn expand_routes_struct(table: &Table, facade: &TokenStream) -> TokenStream {
    let ids = table.routes.iter().map(|route| &route.variant);

    let inserts = table.routes.iter().map(|route| {
        let pattern = &route.full_path;
        let variant = &route.variant;
        quote! {
            inner
                .insert(
                    &#facade::__private::Pattern::parse(#pattern)
                        .expect("routes! validated pattern"),
                    __SundaeRouteId::#variant,
                )
                .expect("routes! validated route table");
        }
    });

    let match_arms = table.routes.iter().map(|route| {
        let variant = &route.variant;
        let body = if route.fields.is_empty() {
            quote!(::std::result::Result::Ok(Route::#variant))
        } else {
            let decoders = route.fields.iter().map(|field| {
                let ident = &field.ident;
                let name = &field.name;
                match &field.ty {
                    FieldType::PathTail => quote! {
                        let #ident = #facade::__private::PathTail::parse(
                            __matched.param(#name).expect("routes! matched capture"),
                        )
                        .map_err(|_| #facade::__private::MatchError::NotFound)?;
                    },
                    FieldType::Typed(ty) => {
                        let ty = &**ty;
                        quote! {
                            let #ident = #facade::__private::parse_capture::<#ty>(
                                __matched.param(#name).expect("routes! matched capture"),
                            )
                            .ok_or(#facade::__private::MatchError::NotFound)?;
                        }
                    }
                }
            });
            let idents = route.fields.iter().map(|field| &field.ident);
            quote!({
                #(#decoders)*
                ::std::result::Result::Ok(Route::#variant { #(#idents),* })
            })
        };
        quote!(__SundaeRouteId::#variant => #body)
    });

    quote! {
        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum __SundaeRouteId {
            #(#ids),*
        }

        pub struct Routes {
            inner: #facade::__private::Router<__SundaeRouteId>,
        }

        impl Routes {
            pub fn new() -> Self {
                let mut inner = #facade::__private::Router::new();
                #(#inserts)*
                Self { inner }
            }

            pub fn at(&self, target: &str) -> ::std::result::Result<Route, #facade::__private::MatchError> {
                let __matched = self.inner.at(target)?;
                match *__matched.id() {
                    #(#match_arms),*
                }
            }
        }

        impl ::std::default::Default for Routes {
            fn default() -> Self {
                Self::new()
            }
        }
    }
}

fn child_payload_ty(child: &MsgChild) -> TokenStream {
    match &child.payload {
        ChildPayload::Page { message_ty, .. } => quote!(#message_ty),
        ChildPayload::Layout { node_msg, .. } => quote!(#node_msg),
    }
}

fn expand_layout(layout: &LayoutInfo) -> TokenStream {
    let node = &layout.node_msg;
    let layout_ty = &layout.layout_ty;
    let layout_message = &layout.layout_msg_ty;
    let owner = layout.owner_name.as_str();

    let variants = layout.children.iter().map(|child| {
        let variant = &child.variant;
        let payload = child_payload_ty(child);
        quote!(#variant(#payload))
    });

    let owner_arms = layout.children.iter().map(|child| {
        let variant = &child.variant;
        match &child.payload {
            ChildPayload::Page { owner_name, .. } => {
                let owner = owner_name.as_str();
                quote!(Self::#variant(_) => #owner)
            }
            ChildPayload::Layout { .. } => {
                quote!(Self::#variant(__message) => __message.owner_name())
            }
        }
    });

    quote! {
        const _: () = {
            #[allow(dead_code)]
            fn __sundae_layout_type_must_exist() {
                let _ = ::std::marker::PhantomData::<#layout_ty>;
            }
        };

        #[derive(Clone)]
        #[allow(clippy::enum_variant_names)]
        pub enum #node {
            Layout(#layout_message),
            #(#variants),*
        }

        impl #node {
            pub fn owner_name(&self) -> &'static str {
                match self {
                    Self::Layout(_) => #owner,
                    #(#owner_arms),*
                }
            }
        }

        impl ::std::convert::From<#layout_message> for #node {
            fn from(__message: #layout_message) -> Self {
                Self::Layout(__message)
            }
        }

    }
}

fn expand_root_message(table: &Table) -> TokenStream {
    let variants = table.root_children.iter().map(|child| {
        let variant = &child.variant;
        let payload = child_payload_ty(child);
        quote!(#variant(#payload))
    });

    let owner_arms = table.root_children.iter().map(|child| {
        let variant = &child.variant;
        match &child.payload {
            ChildPayload::Page { owner_name, .. } => {
                let owner = owner_name.as_str();
                quote!(Self::#variant(_) => #owner)
            }
            ChildPayload::Layout { .. } => {
                quote!(Self::#variant(__message) => __message.owner_name())
            }
        }
    });

    quote! {
        #[derive(Clone)]
        #[allow(clippy::enum_variant_names)]
        pub enum RootMessage {
            #(#variants),*
        }

        impl RootMessage {
            pub fn owner_name(&self) -> &'static str {
                match self {
                    #(#owner_arms),*
                }
            }
        }
    }
}
