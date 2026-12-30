use std::collections::BTreeMap;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::Ident;

use crate::naming;
use crate::validate::{ChildPayload, FieldType, LayoutInfo, MsgChild, RouteInfo, Table};

pub(crate) fn expand_runtime(table: &Table, facade: &TokenStream) -> TokenStream {
    let Some(shared_ty) = &table.shared else {
        return TokenStream::new();
    };
    let layouts = &table.layouts;
    let routes = &table.routes;
    let domains = &table.domains;

    let layout_variants: Vec<&Ident> = layouts.iter().map(|layout| &layout.variant).collect();
    let layout_tys: Vec<&syn::Path> = layouts.iter().map(|layout| &layout.layout_ty).collect();
    let layout_msg_tys: Vec<&syn::Path> =
        layouts.iter().map(|layout| &layout.layout_msg_ty).collect();
    let layout_modules: Vec<&syn::Path> =
        layouts.iter().map(|layout| &layout.layout_module).collect();
    let layout_update_fns: Vec<syn::Path> = layout_modules
        .iter()
        .map(|module| naming::append_path(module, "update"))
        .collect();
    let layout_init_fns: Vec<syn::Path> = layout_modules
        .iter()
        .map(|module| naming::append_path(module, "init"))
        .collect();
    let layout_owner_names: Vec<&str> = layouts
        .iter()
        .map(|layout| layout.owner_name.as_str())
        .collect();
    let layout_depths: Vec<u32> = layouts.iter().map(|layout| layout.depth).collect();
    let layout_snake: Vec<String> = layout_variants
        .iter()
        .map(|variant| naming::snake_case(&variant.to_string()))
        .collect();
    let layout_accessors: Vec<Ident> = layout_snake
        .iter()
        .map(|name| format_ident!("layout_{name}"))
        .collect();
    let layout_helpers: Vec<Ident> = layout_snake
        .iter()
        .map(|name| format_ident!("__update_layout_{name}"))
        .collect();

    let page_variants: Vec<&Ident> = routes.iter().map(|route| &route.variant).collect();
    let page_tys: Vec<&syn::Path> = routes.iter().map(|route| &route.page_ty).collect();
    let page_msg_tys: Vec<&syn::Path> = routes.iter().map(|route| &route.page_msg_ty).collect();
    let page_modules: Vec<&syn::Path> = routes.iter().map(|route| &route.page_module).collect();
    let page_update_fns: Vec<syn::Path> = page_modules
        .iter()
        .map(|module| naming::append_path(module, "update"))
        .collect();
    let page_init_fns: Vec<syn::Path> = page_modules
        .iter()
        .map(|module| naming::append_path(module, "init"))
        .collect();
    let page_owner_names: Vec<String> = routes
        .iter()
        .map(|route| naming::path_to_string(&route.page_ty))
        .collect();
    let page_snake: Vec<String> = page_variants
        .iter()
        .map(|variant| naming::snake_case(&variant.to_string()))
        .collect();
    let page_accessors: Vec<Ident> = page_snake
        .iter()
        .map(|name| format_ident!("page_{name}"))
        .collect();
    let page_helpers: Vec<Ident> = page_snake
        .iter()
        .map(|name| format_ident!("__update_page_{name}"))
        .collect();

    let domain_variants: Vec<&Ident> = domains.iter().map(|domain| &domain.variant).collect();
    let domain_fields: Vec<&Ident> = domains.iter().map(|domain| &domain.field).collect();
    let domain_msg_tys: Vec<&syn::Path> = domains.iter().map(|domain| &domain.message_ty).collect();
    let domain_names: Vec<&str> = domains.iter().map(|domain| domain.name.as_str()).collect();
    let domain_helpers: Vec<Ident> = domain_fields
        .iter()
        .map(|field| format_ident!("__update_domain_{}", naming::ident_key(field)))
        .collect();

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
    let mut message_types: BTreeMap<String, syn::Path> = BTreeMap::new();
    for ty in page_msg_tys
        .iter()
        .chain(layout_msg_tys.iter())
        .chain(domain_msg_tys.iter())
    {
        message_types
            .entry(naming::path_to_string(ty))
            .or_insert_with(|| (*ty).clone());
    }
    let message_types: Vec<syn::Path> = message_types.into_values().collect();

    let owner_chain_literals: Vec<String> = {
        let mut names = vec!["page".to_owned()];
        for layout in layouts.iter().rev() {
            names.push(layout.owner_name.clone());
        }
        names.extend(domains.iter().map(|domain| domain.name.clone()));
        names
    };

    let route_arms_for_guards = routes.iter().map(|route| {
        let variant = &route.variant;
        let pattern = if route.fields.is_empty() {
            quote!(Route::#variant)
        } else {
            quote!(Route::#variant { .. })
        };
        let checks = route.guard_paths.iter().map(|guard| {
            quote! {
                let __guard: Guard = #facade::call_guard(#guard, &__ctx);
                if !matches!(__guard, Guard::Allow) {
                    return __guard;
                }
            }
        });
        quote! {
            #pattern => {
                #(#checks)*
                Guard::Allow
            }
        }
    });

    let page_helpers_tokens = routes.iter().enumerate().map(|(index, route)| {
        let helper = &page_helpers[index];
        let page_accessor = &page_accessors[index];
        let variant = route.variant.clone();
        let page_ty = &route.page_ty;
        let page_msg_ty = &route.page_msg_ty;
        let update_fn = &page_update_fns[index];
        quote! {
            fn #helper(&mut self, message: #page_msg_ty) -> #facade::Cmd<AppMessage> {
                let App { shared, capabilities, layouts, page, route, query, fragment, instances, .. } = self;
                let Some(__route) = route.clone() else {
                    return #facade::Cmd::none();
                };
                let Some(__page) = page.as_mut() else {
                    return #facade::Cmd::none();
                };
                let __AnyPage::#variant(__state) = __page else {
                    return #facade::Cmd::none();
                };
                let __id = instances.page().expect("active page instance").id();
                let __ctx = __Context::__new(
                    shared,
                    capabilities,
                    layouts,
                    &__route,
                    query.as_str(),
                    fragment.as_deref(),
                );
                let __cmd = #facade::call_update(#update_fn, __state, message, &__ctx);
                __cmd.map_owner(
                    move |__m| AppMessage::Page {
                        target: __id,
                        message: __PageMessage::#variant(__m),
                    },
                    |__u| __u,
                    |__n| __n,
                )
            }

            /// Borrow the active state for this page type, if mounted.
            pub fn #page_accessor(&self) -> ::core::option::Option<&#page_ty> {
                match self.page.as_ref() {
                    ::core::option::Option::Some(__AnyPage::#variant(__state)) => {
                        ::core::option::Option::Some(__state)
                    }
                    _ => ::core::option::Option::None,
                }
            }
        }
    });

    let layout_helpers_tokens = layouts.iter().enumerate().map(|(index, layout)| {
        let helper = &layout_helpers[index];
        let variant = &layout.variant;
        let layout_ty = &layout.layout_ty;
        let layout_msg_ty = &layout.layout_msg_ty;
        let update_fn = &layout_update_fns[index];
        let accessor = &layout_accessors[index];
        quote! {
            fn #helper(&mut self, message: #layout_msg_ty) -> #facade::Cmd<AppMessage> {
                let App { shared, capabilities, layouts, route, query, fragment, instances, .. } = self;
                let Some(__route) = route.clone() else {
                    return #facade::Cmd::none();
                };
                let Some(__index) = layouts
                    .iter()
                    .position(|layout| matches!(layout, __AnyLayout::#variant(_)))
                else {
                    return #facade::Cmd::none();
                };
                let __id = instances
                    .layouts()
                    .get(__index)
                    .expect("mounted layout instance")
                    .id();
                let (__before, __rest) = layouts.split_at_mut(__index);
                let (__target, _) = __rest.split_first_mut().expect("index is in bounds");
                let __AnyLayout::#variant(__state) = __target else {
                    unreachable!("variant was located above");
                };
                let __ctx = __Context::__new(
                    shared,
                    capabilities,
                    __before,
                    &__route,
                    query.as_str(),
                    fragment.as_deref(),
                );
                let __cmd = #facade::call_update(#update_fn, __state, message, &__ctx);
                __cmd.map_owner(
                    move |__m| AppMessage::Layout {
                        target: __id,
                        message: __LayoutMessage::#variant(__m),
                    },
                    |__u| __u,
                    |__n| __n,
                )
            }

            /// Borrow the active state for this layout type, if mounted.
            pub fn #accessor(&self) -> ::core::option::Option<&#layout_ty> {
                self.layouts.iter().find_map(|layout| match layout {
                    __AnyLayout::#variant(__state) => {
                        ::core::option::Option::Some(__state)
                    }
                    _ => ::core::option::Option::None,
                })
            }

        }
    });

    let domain_helpers_tokens = domains.iter().enumerate().map(|(index, domain)| {
        let helper = &domain_helpers[index];
        let field = &domain.field;
        let msg_ty = &domain.message_ty;
        let state_ty = &domain.state_ty;
        let update_fn = &domain.update_fn;
        let variant = &domain.variant;
        quote! {
            fn #helper(&mut self, message: #msg_ty) -> #facade::Cmd<AppMessage> {
                let __state: &mut #state_ty = &mut self.shared.#field;
                let __ctx = __DomainContext {
                    capabilities: &self.capabilities,
                };
                let __cmd = #facade::call_update(#update_fn, __state, message, &__ctx);
                __cmd.map_owner(
                    |__m| AppMessage::Domain(SharedMessage::#variant(__m)),
                    |__u| __u,
                    |__n| __n,
                )
            }
        }
    });

    let captures_arms = routes.iter().map(|route| {
        let pattern = route_pattern_with_fields(route);
        let values = route.fields.iter().map(|field| {
            let ident = &field.ident;
            quote!(#ident.to_string())
        });
        quote!(#pattern => ::std::vec![#(#values),*])
    });

    let tail_arms = routes.iter().map(|route| {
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
    });

    let layout_init_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let node_id = layout.node_id;
        let variant = &layout.variant;
        let init_fn = &layout_init_fns[index];
        quote! {
            #node_id => {
                let (__state, __cmd) = #facade::call_init(#init_fn, &__ctx);
                let __cmd = __cmd.map_owner(
                    move |__m| AppMessage::Layout {
                        target: __layout_instance_id,
                        message: __LayoutMessage::#variant(__m),
                    },
                    |__upstream| __upstream,
                    |__navigation| __navigation,
                );
                (__AnyLayout::#variant(__state), __cmd)
            }
        }
    });

    let page_init_arms = routes.iter().enumerate().map(|(index, route)| {
        let variant = &route.variant;
        let init_fn = &page_init_fns[index];
        let pattern = if route.fields.is_empty() {
            quote!(Route::#variant)
        } else {
            quote!(Route::#variant { .. })
        };
        quote! {
            #pattern => {
                let (__state, __cmd) = #facade::call_init(#init_fn, &__ctx);
                let __cmd = __cmd.map_owner(
                    move |__m| AppMessage::Page {
                        target: __page_instance_id,
                        message: __PageMessage::#variant(__m),
                    },
                    |__upstream| __upstream,
                    |__navigation| __navigation,
                );
                (__AnyPage::#variant(__state), __cmd)
            }
        }
    });

    let route_map: BTreeMap<String, &RouteInfo> = routes
        .iter()
        .map(|route| (route.variant.to_string(), route))
        .collect();
    let root_arms = render_outlet(
        &table.root_children,
        layouts,
        &route_map,
        &page_helpers,
        &layout_helpers,
        &page_snake,
        quote!(RootMessage),
    );
    let root_dispatch = quote! {
        fn __dispatch_root(&mut self, message: RootMessage) -> #facade::Cmd<AppMessage> {
            match message {
                #(#root_arms)*
            }
        }
    };

    let owner_of_page_arms = routes.iter().enumerate().map(|(index, route)| {
        let variant = &route.variant;
        let owner = &page_owner_names[index];
        quote!(__PageMessage::#variant(_) => #owner)
    });
    let owner_of_layout_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let variant = &layout.variant;
        let owner = &layout_owner_names[index];
        quote!(__LayoutMessage::#variant(_) => #owner)
    });
    let owner_of_domain_arms = domains.iter().enumerate().map(|(index, domain)| {
        let variant = &domain.variant;
        let name = &domain_names[index];
        quote!(SharedMessage::#variant(_) => #name)
    });

    let update_layout_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let variant = &layout.variant;
        let helper = &layout_helpers[index];
        quote!(__LayoutMessage::#variant(__m) => self.#helper(__m))
    });
    let update_page_arms = routes.iter().enumerate().map(|(index, route)| {
        let variant = &route.variant;
        let helper = &page_helpers[index];
        quote!(__PageMessage::#variant(__m) => self.#helper(__m))
    });
    let update_domain_arms = domains.iter().enumerate().map(|(index, domain)| {
        let variant = &domain.variant;
        let helper = &domain_helpers[index];
        quote!(SharedMessage::#variant(__m) => self.#helper(__m))
    });
    let deliver_layout_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let variant = &layout.variant;
        let helper = &layout_helpers[index];
        quote!(AppUpstream::#variant(__m) => self.#helper(__m))
    });
    let deliver_domain_arms = domains.iter().enumerate().map(|(index, domain)| {
        let variant = &domain.variant;
        let helper = &domain_helpers[index];
        quote!(AppUpstream::#variant(__m) => self.#helper(__m))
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

    let message_type_impls = message_types.iter().map(|ty| {
        quote! {
            impl #facade::OwnerMessage for #ty {
                type Upstream = AppUpstream;
                type Route = Route;
            }
        }
    });

    let has_layout_impls = layouts.iter().map(|layout| {
        let variant = &layout.variant;
        let layout_ty = &layout.layout_ty;
        let owner_name = &layout.owner_name;
        quote! {
            impl #facade::HasLayout<#layout_ty> for __Context<'_> {
                fn layout(&self) -> &#layout_ty {
                    for __layout in self.layouts.iter() {
                        if let __AnyLayout::#variant(__inner) = __layout {
                            return __inner;
                        }
                    }
                    panic!("layout `{}` is not mounted in this context", #owner_name);
                }
            }
        }
    });
    let app_has_layout_impls = layouts.iter().map(|layout| {
        let variant = &layout.variant;
        let layout_ty = &layout.layout_ty;
        let owner_name = &layout.owner_name;
        quote! {
            impl #facade::HasLayout<#layout_ty> for App {
                fn layout(&self) -> &#layout_ty {
                    for __layout in self.layouts.iter() {
                        if let __AnyLayout::#variant(__inner) = __layout {
                            return __inner;
                        }
                    }
                    panic!("layout `{}` is not mounted in this context", #owner_name);
                }
            }
        }
    });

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
    let owner_of_domain_body = if domains.is_empty() {
        quote!(match *__message {})
    } else {
        quote! {
            match __message {
                #(#owner_of_domain_arms),*
            }
        }
    };
    let owner_of_layout_body = if layouts.is_empty() {
        quote!(match *message {})
    } else {
        quote! {
            match message {
                #(#owner_of_layout_arms),*
            }
        }
    };
    let update_layout_body = if layouts.is_empty() {
        quote!(match message {})
    } else {
        quote! {
            match message {
                #(#update_layout_arms),*
            }
        }
    };
    let update_domain_body = if domains.is_empty() {
        quote!(match __message {})
    } else {
        quote! {
            match __message {
                #(#update_domain_arms),*
            }
        }
    };
    let deliver_arms: Vec<TokenStream> = deliver_layout_arms.chain(deliver_domain_arms).collect();

    let page_subscription_arms = routes.iter().map(|route| {
        let page_variant = &route.variant;
        let subscriptions_fn = naming::append_path(&route.page_module, "subscriptions");
        quote! {
            __AnyPage::#page_variant(__state) => {
                let __subscription = #facade::call_subscriptions(#subscriptions_fn, __state, self);
                __subscriptions.push(
                    __subscription
                        .with(__instance_id)
                        .map(|(__target, __message)| AppMessage::Page {
                            target: __target,
                            message: __PageMessage::#page_variant(__message),
                        }),
                );
            }
        }
    });
    let layout_subscription_blocks = layouts.iter().map(|layout| {
        let layout_variant = &layout.variant;
        let subscriptions_fn = naming::append_path(&layout.layout_module, "subscriptions");
        quote! {
            if let Some(__index) = self
                .layouts
                .iter()
                .position(|__layout| matches!(__layout, __AnyLayout::#layout_variant(_)))
            {
                let __instance_id = self.instances.layouts()[__index].id();
                let __AnyLayout::#layout_variant(__state) = &self.layouts[__index] else {
                    unreachable!("layout variant was located above");
                };
                let __subscription = #facade::call_subscriptions(#subscriptions_fn, __state, self);
                __subscriptions.push(
                    __subscription
                        .with(__instance_id)
                        .map(|(__target, __message)| AppMessage::Layout {
                            target: __target,
                            message: __LayoutMessage::#layout_variant(__message),
                        }),
                );
            }
        }
    });
    let domain_subscription_blocks = domains.iter().map(|domain| {
        let field = &domain.field;
        let subscriptions_fn = &domain.subscriptions_fn;
        let variant = &domain.variant;
        quote! {
            {
                let __ctx = __DomainContext {
                    capabilities: &self.capabilities,
                };
                let __subscription = #facade::call_subscriptions(
                    #subscriptions_fn,
                    &self.shared.#field,
                    &__ctx,
                );
                __subscriptions.push(
                    __subscription.map(|__message| {
                        AppMessage::Domain(SharedMessage::#variant(__message))
                    }),
                );
            }
        }
    });

    let view_arms = routes.iter().map(|route| {
        let page_variant = &route.variant;
        let chain = build_view_chain(route, layouts, facade);
        quote! {
            ::core::option::Option::Some(__AnyPage::#page_variant(__page_state)) => {
                #chain
            }
        }
    });

    let layout_mount_block = if layouts.is_empty() {
        quote!()
    } else {
        quote! {
            for __key in &__target_chain.layouts()[__keep..] {
                let __layout_index = self.layouts.len();
                let __layout_instance_id = self
                    .instances
                    .layouts()
                    .get(__layout_index)
                    .expect("transition mounted layout instance")
                    .id();
                let (__state, __cmd) = {
                    let __ctx = __Context::__new(
                        &self.shared,
                        &self.capabilities,
                        &self.layouts,
                        &route,
                        &query,
                        fragment.as_deref(),
                    );
                    match __key.node().index() {
                        #(#layout_init_arms)*
                        _ => unreachable!("route chain referenced an unknown layout node"),
                    }
                };
                self.layouts.push(__state);
                self.pending_init.push(__cmd);
            }
        }
    };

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

        #[allow(dead_code)]
        enum __AnyLayout {
            #(#layout_variants(#layout_tys)),*
        }

        #[allow(dead_code)]
        enum __AnyPage {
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

        /// The app-level message enum: UI wrapper messages plus instance-addressed task results.
        pub enum AppMessage {
            /// A message produced by the generated UI message wrappers.
            Root(RootMessage),
            /// A page-owned task result addressed to a page instance.
            Page {
                /// Target page instance.
                target: #facade::InstanceId,
                /// Page message payload.
                message: __PageMessage,
            },
            /// A layout-owned task result addressed to a layout instance.
            Layout {
                /// Target layout instance.
                target: #facade::InstanceId,
                /// Layout message payload.
                message: __LayoutMessage,
            },
            /// A shared-domain task result.
            Domain(SharedMessage),
        }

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

        impl #facade::OwnerMessage for AppMessage {
            type Upstream = AppUpstream;
            type Route = Route;
        }

        struct __DomainContext<'a> {
            capabilities: &'a #facade::Capabilities,
        }

        impl #facade::HasCapabilities for __DomainContext<'_> {
            fn capabilities(&self) -> &#facade::Capabilities {
                self.capabilities
            }
        }

        struct __Context<'a> {
            shared: &'a #shared_ty,
            capabilities: &'a #facade::Capabilities,
            layouts: &'a [__AnyLayout],
            captures: ::std::vec::Vec<::std::string::String>,
            tail: ::core::option::Option<#facade::PathTail>,
            query: ::std::string::String,
            path: ::std::string::String,
            fragment: ::core::option::Option<::std::string::String>,
        }

        impl<'a> __Context<'a> {
            fn __new(
                shared: &'a #shared_ty,
                capabilities: &'a #facade::Capabilities,
                layouts: &'a [__AnyLayout],
                route: &Route,
                query: &str,
                fragment: ::core::option::Option<&str>,
            ) -> Self {
                Self {
                    shared,
                    capabilities,
                    layouts,
                    captures: __captures(route),
                    tail: __path_tail(route),
                    query: query.to_owned(),
                    path: route.path(),
                    fragment: fragment.map(str::to_owned),
                }
            }
        }

        impl #facade::HasShared for __Context<'_> {
            type Shared = #shared_ty;

            fn shared(&self) -> &#shared_ty {
                self.shared
            }
        }

        impl #facade::HasCapabilities for __Context<'_> {
            fn capabilities(&self) -> &#facade::Capabilities {
                self.capabilities
            }
        }

        #(#has_layout_impls)*

        impl #facade::HasCaptures for __Context<'_> {
            fn capture_values(&self) -> &[::std::string::String] {
                &self.captures
            }
        }

        impl #facade::HasQuery for __Context<'_> {
            fn query_string(&self) -> &str {
                &self.query
            }
        }

        impl #facade::HasPathTail for __Context<'_> {
            fn path_tail(&self) -> &#facade::PathTail {
                self.tail.as_ref().expect("wildcard tail is present for this route")
            }
        }

        impl #facade::HasRouteInfo for __Context<'_> {
            fn route_info(&self) -> #facade::RouteInfo<'_> {
                #facade::RouteInfo {
                    path: &self.path,
                    query: (!self.query.is_empty()).then_some(self.query.as_str()),
                    fragment: self.fragment.as_deref(),
                }
            }
        }

        impl #facade::HasShared for App {
            type Shared = #shared_ty;

            fn shared(&self) -> &#shared_ty {
                &self.shared
            }
        }

        impl #facade::HasCapabilities for App {
            fn capabilities(&self) -> &#facade::Capabilities {
                &self.capabilities
            }
        }

        #(#app_has_layout_impls)*

        impl #facade::HasCaptures for App {
            fn capture_values(&self) -> &[::std::string::String] {
                &self.captures
            }
        }

        impl #facade::HasQuery for App {
            fn query_string(&self) -> &str {
                &self.query
            }
        }

        impl #facade::HasPathTail for App {
            fn path_tail(&self) -> &#facade::PathTail {
                self.tail.as_ref().expect("wildcard tail is present for this route")
            }
        }

        impl #facade::HasRouteInfo for App {
            fn route_info(&self) -> #facade::RouteInfo<'_> {
                #facade::RouteInfo {
                    path: &self.path,
                    query: (!self.query.is_empty()).then_some(self.query.as_str()),
                    fragment: self.fragment.as_deref(),
                }
            }
        }

        fn __captures(route: &Route) -> ::std::vec::Vec<::std::string::String> {
            match route {
                #(#captures_arms),*
            }
        }

        fn __path_tail(route: &Route) -> ::core::option::Option<#facade::PathTail> {
            match route {
                #(#tail_arms),*
            }
        }

        fn __format_location(
            path: &str,
            query: &str,
            fragment: ::core::option::Option<&str>,
        ) -> ::std::string::String {
            let mut location = path.to_owned();
            if !query.is_empty() {
                location.push('?');
                location.push_str(query);
            }
            if let Some(fragment) = fragment {
                location.push('#');
                location.push_str(fragment);
            }
            location
        }

        fn __apply_history<D: #facade::Driver>(
            driver: &mut D,
            action: #facade::HistoryAction,
        ) {
            match action {
                #facade::HistoryAction::Push(location) => driver.push(&location),
                #facade::HistoryAction::Replace(location) => driver.replace(&location),
                #facade::HistoryAction::Back => driver.back(),
                #facade::HistoryAction::Forward => driver.forward(),
            }
        }

        /// The generated headless application runtime for this route table.
        pub struct App {
            /// Application-composed shared state.
            pub shared: #shared_ty,
            /// Target-provided capability environment.
            pub capabilities: #facade::Capabilities,
            layouts: ::std::vec::Vec<__AnyLayout>,
            page: ::core::option::Option<__AnyPage>,
            instances: #facade::InstanceSet,
            allocator: #facade::InstanceIdAllocator,
            route: ::core::option::Option<Route>,
            query: ::std::string::String,
            fragment: ::core::option::Option<::std::string::String>,
            captures: ::std::vec::Vec<::std::string::String>,
            path: ::std::string::String,
            tail: ::core::option::Option<#facade::PathTail>,
            routes: Routes,
            guard_loop: ::core::option::Option<::std::vec::Vec<Route>>,
            pending_tasks: ::std::vec::Vec<#facade::Task<AppMessage>>,
            pending_init: ::std::vec::Vec<#facade::Cmd<AppMessage>>,
            pending_history: ::core::option::Option<#facade::HistoryAction>,
        }

        impl App {
            /// Create an empty app with the route router, shared state, and target capabilities.
            pub fn new(shared: #shared_ty, capabilities: #facade::Capabilities) -> Self {
                Self {
                    shared,
                    capabilities,
                    layouts: ::std::vec::Vec::new(),
                    page: ::core::option::Option::None,
                    instances: #facade::InstanceSet::new(),
                    allocator: #facade::InstanceIdAllocator::new(),
                    route: ::core::option::Option::None,
                    query: ::std::string::String::new(),
                    fragment: ::core::option::Option::None,
                    captures: ::std::vec::Vec::new(),
                    path: ::std::string::String::new(),
                    tail: ::core::option::Option::None,
                    routes: Routes::new(),
                    guard_loop: ::core::option::Option::None,
                    pending_tasks: ::std::vec::Vec::new(),
                    pending_init: ::std::vec::Vec::new(),
                    pending_history: ::core::option::Option::None,
                }
            }

            /// The current typed route, if a page is mounted.
            pub fn route(&self) -> ::core::option::Option<&Route> {
                self.route.as_ref()
            }

            /// The active page instance id, if any.
            pub fn page_id(&self) -> ::core::option::Option<#facade::InstanceId> {
                self.instances.page().map(|page| page.id())
            }

            /// Active layout instance ids from outermost to innermost.
            pub fn layout_ids(&self) -> ::std::vec::Vec<#facade::InstanceId> {
                self.instances.layouts().iter().map(|layout| layout.id()).collect()
            }

            /// The redirect chain of the last navigation that exceeded the guard limit.
            pub fn guard_loop(&self) -> ::core::option::Option<&[Route]> {
                self.guard_loop.as_deref()
            }

            /// Drain tasks produced by page/layout `init` during navigation.
            pub fn take_pending_tasks(&mut self) -> #facade::Task<AppMessage> {
                let pending = ::std::mem::take(&mut self.pending_tasks);
                if pending.is_empty() {
                    #facade::Task::none()
                } else {
                    #facade::Task::batch(pending)
                }
            }

            /// The current resolved location including preserved query and fragment.
            pub fn location(&self) -> ::core::option::Option<::std::string::String> {
                self.route.as_ref().map(|_| {
                    __format_location(&self.path, &self.query, self.fragment.as_deref())
                })
            }

            /// The history operation resolved by the last update, not yet flushed.
            pub fn pending_history_action(&self) -> ::core::option::Option<&#facade::HistoryAction> {
                self.pending_history.as_ref()
            }

            /// Take the history operation resolved by the last update, if any.
            pub fn take_history_action(&mut self) -> ::core::option::Option<#facade::HistoryAction> {
                self.pending_history.take()
            }

            /// Apply any pending resolved history operation to `driver`.
            pub fn flush_history(&mut self, driver: &mut impl #facade::Driver) {
                if let Some(action) = self.pending_history.take() {
                    __apply_history(driver, action);
                }
            }

            /// Resolve a location path (with optional query/fragment), guards, and mount state.
            ///
            /// This is the path for startup and external history events: the
            /// driver already points at `target`, so no driver operation is
            /// recorded.
            pub fn visit(&mut self, target: &str) -> ::core::result::Result<(), #facade::__private::MatchError> {
                self.pending_history = ::core::option::Option::None;
                let __split = #facade::split_target(target);
                match self.routes.at(target) {
                    Ok(route) => {
                        let __query = __split.query.unwrap_or("").to_owned();
                        let __fragment = __split.fragment.map(str::to_owned);
                        let _ = self.__resolve_route(route, __query, __fragment);
                        let __init_task = self
                            .__flush_init_effects()
                            .unwrap_or_else(|_| #facade::Task::none());
                        if __init_task.units() > 0 {
                            self.pending_tasks.push(__init_task);
                        }
                        Ok(())
                    }
                    Err(error) => {
                        self.guard_loop = ::core::option::Option::None;
                        self.__clear_not_found();
                        Err(error)
                    }
                }
            }

            /// Resolve an external history event location. Invalid paths and
            /// unmatched routes clear the app to not-found.
            pub fn handle_history_event(&mut self, event: &#facade::HistoryEvent) {
                let _ = self.visit(&event.location);
            }

            /// Activate a link target: resolve guards first, then push the final
            /// location or replace it when a guard redirected.
            pub fn navigate(
                &mut self,
                driver: &mut impl #facade::Driver,
                target: &str,
            ) -> ::core::result::Result<(), #facade::__private::MatchError> {
                self.pending_history = ::core::option::Option::None;
                let __split = #facade::split_target(target);
                let __query = __split.query.unwrap_or("").to_owned();
                let __fragment = __split.fragment.map(str::to_owned);
                match self.routes.at(target) {
                    Ok(route) => {
                        let __initial_location =
                            __format_location(&route.path(), &__query, __fragment.as_deref());
                        let __initial_route = route.clone();
                        let __allowed = self.__resolve_route(route, __query, __fragment);
                        let __init_task = self
                            .__flush_init_effects()
                            .unwrap_or_else(|_| #facade::Task::none());
                        if __init_task.units() > 0 {
                            self.pending_tasks.push(__init_task);
                        }
                        let __action = if let Some(__init_action) = self.pending_history.take() {
                            __init_action
                        } else if __allowed {
                            let __location = self
                                .location()
                                .expect("allowed navigation mounted a route");
                            if self.route.as_ref() == ::core::option::Option::Some(&__initial_route) {
                                #facade::HistoryAction::Push(__location)
                            } else {
                                #facade::HistoryAction::Replace(__location)
                            }
                        } else {
                            #facade::HistoryAction::Push(__initial_location)
                        };
                        __apply_history(driver, __action);
                        Ok(())
                    }
                    Err(error) => {
                        self.guard_loop = ::core::option::Option::None;
                        self.__clear_not_found();
                        if let Ok(__path) = #facade::normalize_path(__split.path) {
                            let __location = __format_location(
                                &__path,
                                __split.query.unwrap_or(""),
                                __split.fragment,
                            );
                            __apply_history(driver, #facade::HistoryAction::Push(__location));
                        }
                        Err(error)
                    }
                }
            }

            /// Run one complete turn for a root message or addressed task result.
            pub fn update(
                &mut self,
                message: impl ::core::convert::Into<AppMessage>,
            ) -> ::core::result::Result<
                #facade::TurnEffects<AppMessage>,
                #facade::WaveLimitExceeded,
            > {
                self.pending_history = ::core::option::Option::None;
                let __message: AppMessage = message.into();
                let mut __effects = #facade::run_turn(self, __message)?;
                self.pending_history = __effects.history_action().cloned();
                let __init_task = self.__flush_init_effects()?;
                if __init_task.units() > 0 {
                    __effects = __effects.with_tasks(__init_task);
                }
                let __pending = self.take_pending_tasks();
                if __pending.units() > 0 {
                    __effects = __effects.with_tasks(__pending);
                }
                __effects = __effects.with_history_action(self.pending_history.clone());
                Ok(__effects)
            }

            /// Run one complete turn and immediately apply its resolved history
            /// operation to `driver`.
            pub fn update_with_driver(
                &mut self,
                driver: &mut impl #facade::Driver,
                message: impl ::core::convert::Into<AppMessage>,
            ) -> ::core::result::Result<
                #facade::TurnEffects<AppMessage>,
                #facade::WaveLimitExceeded,
            > {
                let __effects = self.update(message)?;
                self.flush_history(driver);
                Ok(__effects)
            }

            /// Render the active page and layout chain as a message-mapped element.
            ///
            /// Returns `None` when the app is in the not-found state with no
            /// mounted page. Layout views receive the child outlet last and a
            /// generic message type lifted from their own `Message` via `From`.
            pub fn view(&self) -> ::core::option::Option<#facade::Element<'_, AppMessage>> {
                match self.page.as_ref() {
                    #(#view_arms,)*
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            }

            fn __flush_init_effects(
                &mut self,
            ) -> ::core::result::Result<#facade::Task<AppMessage>, #facade::WaveLimitExceeded> {
                let mut __tasks: ::std::vec::Vec<#facade::Task<AppMessage>> = ::std::vec::Vec::new();
                let __owners = <Self as #facade::RuntimeApp>::owner_chain(self);
                let __owner_refs: ::std::vec::Vec<&str> =
                    __owners.iter().map(::std::string::String::as_str).collect();
                for _ in 0..#facade::MAX_UPSTREAM_WAVES {
                    if self.pending_init.is_empty() {
                        break;
                    }
                    let __commands = ::std::mem::take(&mut self.pending_init);
                    let mut __upstream: ::std::vec::Vec<AppUpstream> = ::std::vec::Vec::new();
                    let mut __navigation = #facade::NavAccumulator::new();
                    for __command in __commands {
                        let (__task, __more_upstream, __intent) = __command.into_parts();
                        if __task.units() > 0 {
                            __tasks.push(__task);
                        }
                        __upstream.extend(__more_upstream);
                        if let Some(__intent) = __intent {
                            __navigation.record("init", __intent);
                        }
                    }
                    #facade::drain_upstream_waves(__upstream, &__owner_refs, |__upstream| {
                        let __command = <Self as #facade::RuntimeApp>::deliver_upstream(self, __upstream);
                        let (__task, __more_upstream, __intent) = __command.into_parts();
                        if __task.units() > 0 {
                            __tasks.push(__task);
                        }
                        if let Some(__intent) = __intent {
                            __navigation.record("upstream", __intent);
                        }
                        __more_upstream
                    })?;
                    if let Some(__intent) = __navigation.into_intent() {
                        if let Some(__action) =
                            <Self as #facade::RuntimeApp>::resolve_navigation(self, __intent)
                        {
                            self.pending_history = ::core::option::Option::Some(__action);
                        }
                    }
                }
                if __tasks.is_empty() {
                    Ok(#facade::Task::none())
                } else {
                    Ok(#facade::Task::batch(__tasks))
                }
            }

            fn __evaluate_guards(
                &self,
                candidate: &Route,
                query: &str,
                fragment: ::core::option::Option<&str>,
            ) -> Guard {
                let __ctx = __Context::__new(
                    &self.shared,
                    &self.capabilities,
                    &self.layouts,
                    candidate,
                    query,
                    fragment,
                );
                match candidate {
                    #(#route_arms_for_guards),*
                }
            }

            fn __resolve_route(
                &mut self,
                initial: Route,
                query: ::std::string::String,
                fragment: ::core::option::Option<::std::string::String>,
            ) -> bool {
                let __resolution = {
                    let __app = &*self;
                    #facade::resolve_guards(initial, |candidate| {
                        __app.__evaluate_guards(candidate, &query, fragment.as_deref())
                    })
                };
                self.guard_loop = ::core::option::Option::None;
                match __resolution {
                    Ok(#facade::GuardResolution::Allowed(route)) => {
                        self.__commit(route, query, fragment);
                        true
                    }
                    Ok(#facade::GuardResolution::NotFound) => {
                        self.__clear_not_found();
                        false
                    }
                    Err(error) => {
                        self.guard_loop = ::core::option::Option::Some(error.chain().to_vec());
                        self.__clear_not_found();
                        false
                    }
                }
            }

            fn __navigate_command(&mut self, route: Route, push: bool) -> ::core::option::Option<#facade::HistoryAction> {
                let __query = self.query.clone();
                let __fragment = self.fragment.clone();
                let __initial_location =
                    __format_location(&route.path(), &__query, __fragment.as_deref());
                let __initial_route = route.clone();
                let __allowed = self.__resolve_route(route, __query, __fragment);
                let __location = if __allowed {
                    self.location().expect("allowed route mounted")
                } else {
                    __initial_location
                };
                let __action = if push
                    && (!__allowed
                        || self.route.as_ref() == ::core::option::Option::Some(&__initial_route))
                {
                    #facade::HistoryAction::Push(__location)
                } else {
                    #facade::HistoryAction::Replace(__location)
                };
                ::core::option::Option::Some(__action)
            }

            fn __clear_not_found(&mut self) {
                self.route = ::core::option::Option::None;
                self.query.clear();
                self.fragment = ::core::option::Option::None;
                self.captures.clear();
                self.path.clear();
                self.tail = ::core::option::Option::None;
                self.pending_init.clear();
                self.page = ::core::option::Option::None;
                self.layouts.clear();
                self.instances = #facade::InstanceSet::new();
            }

            fn __commit(
                &mut self,
                route: Route,
                query: ::std::string::String,
                fragment: ::core::option::Option<::std::string::String>,
            ) {
                let __target_chain = route.chain();
                let __plan = #facade::plan_transition(self.instances.chain().as_ref(), &__target_chain);
                if __plan.unmount_page() {
                    self.page = ::core::option::Option::None;
                }
                let __keep = __plan.kept_layouts();
                self.layouts.truncate(__keep);
                self.route = ::core::option::Option::Some(route.clone());
                self.query = query.clone();
                self.fragment = fragment.clone();
                self.captures = __captures(&route);
                self.path = route.path();
                self.tail = __path_tail(&route);
                self.instances.apply(&__target_chain, &mut self.allocator);

                #layout_mount_block

                if self.page.is_none() {
                    let __page_instance_id = self
                        .instances
                        .page()
                        .expect("transition mounted page instance")
                        .id();
                    let (__page_state, __page_cmd) = {
                        let __ctx = __Context::__new(
                            &self.shared,
                            &self.capabilities,
                            &self.layouts,
                            &route,
                            &query,
                            fragment.as_deref(),
                        );
                        match &route {
                            #(#page_init_arms),*
                        }
                    };
                    self.page = ::core::option::Option::Some(__page_state);
                    self.pending_init.push(__page_cmd);
                }
            }

            #root_dispatch

            fn __update_app_message(&mut self, message: AppMessage) -> #facade::Cmd<AppMessage> {
                match message {
                    AppMessage::Root(__root) => self.__dispatch_root(__root),
                    AppMessage::Page { target, message } => {
                        if self.instances.page().map(|page| page.id()) == ::core::option::Option::Some(target) {
                            match message {
                                #(#update_page_arms),*
                            }
                        } else {
                            #facade::Cmd::none()
                        }
                    }
                    AppMessage::Layout { target, message } => {
                        if self.instances.layouts().iter().any(|layout| layout.id() == target) {
                            #update_layout_body
                        } else {
                            #facade::Cmd::none()
                        }
                    }
                    AppMessage::Domain(__message) => {
                        #update_domain_body
                    }
                }
            }

            #(#page_helpers_tokens)*
            #(#layout_helpers_tokens)*
            #(#domain_helpers_tokens)*
        }

        impl #facade::RuntimeApp for App {
            type Route = Route;
            type Message = AppMessage;

            fn owner_chain(&self) -> ::std::vec::Vec<::std::string::String> {
                ::std::vec![#(#owner_chain_literals.to_owned()),*]
            }

            fn owner_of(&self, message: &AppMessage) -> &'static str {
                match message {
                    AppMessage::Root(__root) => __root.owner_name(),
                    AppMessage::Page { message, .. } => match message {
                        #(#owner_of_page_arms),*
                    },
                    AppMessage::Layout { message, .. } => #owner_of_layout_body,
                    AppMessage::Domain(__message) => #owner_of_domain_body,
                }
            }

            fn update(&mut self, message: AppMessage) -> #facade::Cmd<AppMessage> {
                self.__update_app_message(message)
            }

            fn deliver_upstream(&mut self, upstream: AppUpstream) -> #facade::Cmd<AppMessage> {
                match upstream {
                    #(#deliver_arms),*
                }
            }

            fn subscriptions(&self) -> #facade::Subscription<AppMessage> {
                let mut __subscriptions: ::std::vec::Vec<#facade::Subscription<AppMessage>> =
                    ::std::vec::Vec::new();
                if let ::core::option::Option::Some(__page) = self.page.as_ref() {
                    let __instance_id = self
                        .instances
                        .page()
                        .expect("mounted page instance")
                        .id();
                    match __page {
                        #(#page_subscription_arms),*
                    }
                }
                #(#layout_subscription_blocks)*
                #(#domain_subscription_blocks)*
                #facade::Subscription::batch(__subscriptions)
            }

            fn resolve_navigation(
                &mut self,
                navigation: #facade::Nav<Route>,
            ) -> ::core::option::Option<#facade::HistoryAction> {
                match navigation {
                    #facade::Nav::Push(route) => self.__navigate_command(route, true),
                    #facade::Nav::Replace(route) => self.__navigate_command(route, false),
                    #facade::Nav::Back => {
                        ::core::option::Option::Some(#facade::HistoryAction::Back)
                    }
                    #facade::Nav::Forward => {
                        ::core::option::Option::Some(#facade::HistoryAction::Forward)
                    }
                }
            }
        }

        impl #facade::HostedApp for App {
            type View<'a> = #facade::Element<'a, AppMessage>
            where
                Self: 'a;

            fn create(capabilities: #facade::Capabilities) -> Self {
                App::new(
                    <#shared_ty as ::core::default::Default>::default(),
                    capabilities,
                )
            }

            fn visit(&mut self, location: &str) {
                let _ = App::visit(self, location);
            }

            fn location(&self) -> ::core::option::Option<::std::string::String> {
                App::location(self)
            }

            fn take_pending_tasks(&mut self) -> #facade::Task<AppMessage> {
                App::take_pending_tasks(self)
            }

            fn handle_history_event(&mut self, event: &#facade::HistoryEvent) {
                App::handle_history_event(self, event);
            }

            fn update_with_effects(
                &mut self,
                message: AppMessage,
            ) -> ::core::result::Result<
                #facade::TurnEffects<AppMessage>,
                #facade::WaveLimitExceeded,
            > {
                App::update(self, message)
            }

            fn flush_history(&mut self, driver: &mut impl #facade::Driver) {
                App::flush_history(self, driver);
            }

            fn view(&self) -> ::core::option::Option<#facade::Element<'_, AppMessage>> {
                App::view(self)
            }
        }
    }
}

fn route_pattern_with_fields(route: &RouteInfo) -> TokenStream {
    let variant = &route.variant;
    if route.fields.is_empty() {
        quote!(Route::#variant)
    } else {
        let idents = route.fields.iter().map(|field| &field.ident);
        quote!(Route::#variant { #(#idents),* })
    }
}

#[allow(clippy::too_many_arguments)]
fn render_outlet(
    children: &[MsgChild],
    layouts: &[LayoutInfo],
    route_map: &BTreeMap<String, &RouteInfo>,
    page_helpers: &[Ident],
    layout_helpers: &[Ident],
    page_snake: &[String],
    enum_path: TokenStream,
) -> Vec<TokenStream> {
    children
        .iter()
        .map(|child| {
            let variant = &child.variant;
            let pattern = quote!(#enum_path::#variant(__node));
            match &child.payload {
                ChildPayload::Page { .. } => {
                    let index = find_page_index(route_map, variant, page_snake);
                    let helper = &page_helpers[index];
                    quote!(#pattern => self.#helper(__node),)
                }
                ChildPayload::Layout {
                    node_msg,
                    layout_index,
                } => {
                    let layout = &layouts[*layout_index];
                    let layout_helper = &layout_helpers[*layout_index];
                    let outlet_msg = &layout.outlet_msg;
                    let child_arms = render_outlet(
                        &layout.children,
                        layouts,
                        route_map,
                        page_helpers,
                        layout_helpers,
                        page_snake,
                        quote!(#outlet_msg),
                    );
                    quote! {
                        #pattern => match __node {
                            #node_msg::Layout(__message) => self.#layout_helper(__message),
                            #node_msg::Outlet(__outlet) => match __outlet {
                                #(#child_arms)*
                            },
                        },
                    }
                }
            }
        })
        .collect()
}

fn find_page_index(
    route_map: &BTreeMap<String, &RouteInfo>,
    variant: &Ident,
    page_snake: &[String],
) -> usize {
    let key = variant.to_string();
    if let Some(route) = route_map.get(&key) {
        // page_snake is indexed in declaration order; compare via variant text.
        let snake = naming::snake_case(&route.variant.to_string());
        if let Some(index) = page_snake.iter().position(|candidate| *candidate == snake) {
            return index;
        }
    }
    panic!("page variant `{key}` not found in route index");
}

fn layout_child_variant(layout: &LayoutInfo, child_index: usize) -> &Ident {
    layout
        .children
        .iter()
        .find_map(|child| match &child.payload {
            ChildPayload::Layout { layout_index, .. } if *layout_index == child_index => {
                Some(&child.variant)
            }
            _ => None,
        })
        .expect("route layout chain matches generated layout tree")
}

fn build_view_chain(
    route: &RouteInfo,
    layouts: &[LayoutInfo],
    facade: &TokenStream,
) -> TokenStream {
    let page_view_fn = naming::append_path(&route.page_module, "view");
    let page_message_ty = &route.page_msg_ty;
    let page_span = route
        .page_ty
        .segments
        .last()
        .map(|segment| segment.ident.span())
        .unwrap_or_else(Span::call_site);
    let page_element_decl = quote_spanned! {page_span=>
        let __page_element: #facade::Element<'_, #page_message_ty> =
            #facade::ViewOutput::into_view_output(
                #facade::call_view(#page_view_fn, __page_state, self),
            );
    };
    let route_variant = &route.variant;
    let chain_len = route.layout_indices.len();
    let mut expr = quote!(__page_element);
    if chain_len == 0 {
        return quote! {
            {
                #page_element_decl
                ::core::option::Option::Some(
                    #expr
                        .map(RootMessage::#route_variant)
                        .map(AppMessage::Root),
                )
            }
        };
    }

    for k in (0..chain_len).rev() {
        let layout_index = route.layout_indices[k];
        let layout = &layouts[layout_index];
        let outlet_msg = &layout.outlet_msg;
        let node_msg = &layout.node_msg;
        let child_variant = if k == chain_len - 1 {
            route_variant
        } else {
            layout_child_variant(layout, route.layout_indices[k + 1])
        };
        expr = quote! {
            #expr
                .map(#outlet_msg::#child_variant)
                .map(#node_msg::Outlet)
        };
        let layout_state = &layout.variant;
        let layout_view_fn = naming::append_path(&layout.layout_module, "view");
        let layout_span = layout
            .layout_ty
            .segments
            .last()
            .map(|segment| segment.ident.span())
            .unwrap_or_else(Span::call_site);
        let layout_view_decl = quote_spanned! {layout_span=>
            let __layout_element: #facade::Element<'_, #node_msg> =
                #facade::ViewOutput::into_view_output(
                    #facade::call_outlet_view(#layout_view_fn, __layout_state, #expr, self),
                );
        };
        let slot = k;
        expr = quote! {
            {
                let __layout_state = match &self.layouts[#slot] {
                    __AnyLayout::#layout_state(__state) => __state,
                    _ => unreachable!("active layout chain"),
                };
                #layout_view_decl
                __layout_element
            }
        };
    }

    let outer_layout = &layouts[route.layout_indices[0]];
    let root_variant = &outer_layout.variant;
    quote! {
        {
            #page_element_decl
            ::core::option::Option::Some(
                #expr
                    .map(RootMessage::#root_variant)
                    .map(AppMessage::Root),
            )
        }
    }
}
