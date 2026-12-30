use proc_macro2::{Span, TokenStream};
use quote::quote;

use crate::naming;
use crate::validate::{
    ChildPayload, FieldType, LayoutInfo, LayoutKey, MsgChild, PageKey, RouteInfo, Table,
};

pub(crate) fn expand(table: &Table, facade: &TokenStream) -> TokenStream {
    let route_enum = expand_route_enum(table, facade);
    let route_impl = expand_route_impl(table, facade);
    let routes_struct = expand_routes_struct(table, facade);
    let runtime_enabled = table.shared.is_some();
    let layout_items = table
        .layouts
        .iter()
        .map(|layout| expand_layout(layout, runtime_enabled));
    let root_message = expand_root_message(table, runtime_enabled);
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

    let guard_alias = quote! {
        /// The guard outcome type specialized to this table's generated `Route`.
        pub type Guard = #facade::Guard<Route>;
    };
    let runtime = crate::runtime::expand_runtime(table, facade);

    quote! {
        #guard_alias
        #route_enum
        #route_impl
        #routes_struct
        #(#layout_items)*
        #root_message
        #guard_assertion
        #runtime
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

    let chain_arms = table.routes.iter().map(|route| {
        let pattern = route_pattern(route);
        let layout_keys = route
            .layout_chain
            .iter()
            .map(|key| layout_key_tokens(key, facade));
        let layouts = if route.layout_chain.is_empty() {
            quote!(::std::iter::empty::<#facade::__private::InstanceKey>())
        } else {
            quote!([#(#layout_keys),*])
        };
        let page_key = page_key_tokens(&route.page_key, facade);
        quote! {
            #pattern => #facade::__private::RouteChain::new(#layouts, #page_key)
        }
    });

    let guard_arms = table.routes.iter().map(|route| {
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

            pub fn chain(&self) -> #facade::__private::RouteChain {
                match self {
                    #(#chain_arms),*
                }
            }

            pub fn guards(&self) -> &'static [&'static str] {
                match self {
                    #(#guard_arms),*
                }
            }
        }
    }
}

fn capture_tokens(name: &str, facade: &TokenStream) -> TokenStream {
    let ident = naming::capture_ident(name, Span::call_site()).expect("validated capture name");
    let name = name.to_owned();
    quote!(#facade::__private::Capture::new(#name, #ident.to_string()))
}

fn captures_expr(captures: &[String], facade: &TokenStream) -> TokenStream {
    if captures.is_empty() {
        quote!(::std::iter::empty::<#facade::__private::Capture>())
    } else {
        let captures = captures.iter().map(|name| capture_tokens(name, facade));
        quote!([#(#captures),*])
    }
}

fn layout_key_tokens(key: &LayoutKey, facade: &TokenStream) -> TokenStream {
    let node_id = key.node_id;
    let captures = captures_expr(&key.captures, facade);
    quote! {
        #facade::__private::InstanceKey::new(
            #facade::__private::NodeId::new(#node_id),
            #captures,
        )
    }
}

fn page_key_tokens(key: &PageKey, facade: &TokenStream) -> TokenStream {
    let node_id = key.node_id;
    let captures = captures_expr(&key.captures, facade);
    quote! {
        #facade::__private::InstanceKey::new(
            #facade::__private::NodeId::new(#node_id),
            #captures,
        )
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

fn expand_layout(layout: &LayoutInfo, runtime_enabled: bool) -> TokenStream {
    let node = &layout.node_msg;
    let outlet = &layout.outlet_msg;
    let layout_ty = &layout.layout_ty;
    let layout_message = &layout.layout_msg_ty;
    let owner = layout.owner_name.as_str();

    let variants = layout.children.iter().map(|child| {
        let variant = &child.variant;
        let payload = child_payload_ty(child);
        quote!(#variant(#payload))
    });

    let outlet_owner_arms = layout.children.iter().map(|child| {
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

    let clone_derive = runtime_enabled.then(|| quote!(#[derive(Clone)]));
    quote! {
        const _: () = {
            #[allow(dead_code)]
            fn __sundae_layout_type_must_exist() {
                let _ = ::std::marker::PhantomData::<#layout_ty>;
            }
        };

        #clone_derive
        #[allow(clippy::enum_variant_names)]
        pub enum #outlet {
            #(#variants),*
        }

        impl #outlet {
            pub fn owner_name(&self) -> &'static str {
                match self {
                    #(#outlet_owner_arms),*
                }
            }
        }

        #clone_derive
        #[allow(clippy::enum_variant_names)]
        pub enum #node {
            Layout(#layout_message),
            Outlet(#outlet),
        }

        impl #node {
            pub fn owner_name(&self) -> &'static str {
                match self {
                    Self::Layout(_) => #owner,
                    Self::Outlet(__message) => __message.owner_name(),
                }
            }
        }

        impl ::std::convert::From<#layout_message> for #node {
            fn from(__message: #layout_message) -> Self {
                Self::Layout(__message)
            }
        }

        impl ::std::convert::From<#outlet> for #node {
            fn from(__message: #outlet) -> Self {
                Self::Outlet(__message)
            }
        }
    }
}

fn expand_root_message(table: &Table, runtime_enabled: bool) -> TokenStream {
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

    let clone_derive = runtime_enabled.then(|| quote!(#[derive(Clone)]));
    quote! {
        #clone_derive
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
