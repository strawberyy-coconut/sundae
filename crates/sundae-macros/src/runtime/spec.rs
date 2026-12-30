use proc_macro2::TokenStream;
use quote::quote;

use super::model::RuntimeModel;
use super::view::{build_view_chain, render_root_dispatch};

pub(super) fn expand(model: &RuntimeModel<'_>) -> TokenStream {
    let facade = model.facade;
    let shared_ty = model.shared_ty;
    let layouts = model.layouts;
    let routes = model.routes;
    let domains = model.domains;
    let layout_init_fns = &model.layout_init_fns;
    let layout_update_fns = &model.layout_update_fns;
    let layout_subscription_fns = &model.layout_subscription_fns;
    let layout_owner_names = &model.layout_owner_names;
    let page_init_fns = &model.page_init_fns;
    let page_update_fns = &model.page_update_fns;
    let page_subscription_fns = &model.page_subscription_fns;
    let page_owner_names = &model.page_owner_names;
    let domain_names = &model.domain_names;
    let owner_chain_literals = &model.owner_chain_literals;
    let upstream_variants = &model.upstream_variants;

    let route_arms_for_guards = routes.iter().map(|route| {
        let variant = &route.variant;
        let pattern = if route.fields.is_empty() {
            quote!(Route::#variant)
        } else {
            quote!(Route::#variant { .. })
        };
        let checks = route.guard_paths.iter().map(|guard| {
            quote! {
                let __guard: Guard = #facade::call_guard(#guard, __ctx);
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

    let layout_init_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let node_id = layout.node_id;
        let variant = &layout.variant;
        let init_fn = &layout_init_fns[index];
        quote! {
            #node_id => {
                let (__state, __cmd) = #facade::call_init(#init_fn, __ctx);
                let __cmd = __cmd.map_message(move |__m| AppMessage::Layout {
                    target: __layout_instance_id,
                    message: __LayoutMessage::#variant(__m),
                });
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
                let (__state, __cmd) = #facade::call_init(#init_fn, __ctx);
                let __cmd = __cmd.map_message(move |__m| AppMessage::Page {
                    target: __page_instance_id,
                    message: __PageMessage::#variant(__m),
                });
                (__AnyPage::#variant(__state), __cmd)
            }
        }
    });

    let root_dispatch_arms = render_root_dispatch(model.root_children, layouts, facade);
    let split_root_body = quote! {
        match message {
            #(#root_dispatch_arms)*
        }
    };

    let page_update_arms = routes.iter().enumerate().map(|(index, route)| {
        let variant = &route.variant;
        let update_fn = &page_update_fns[index];
        quote! {
            __PageMessage::#variant(message) => {
                let __AnyPage::#variant(__state) = state else {
                    return ::core::option::Option::None;
                };
                let __cmd = #facade::call_update(#update_fn, __state, message, __ctx);
                ::core::option::Option::Some(__cmd.map_message(move |__m| AppMessage::Page {
                    target,
                    message: __PageMessage::#variant(__m),
                }))
            }
        }
    });

    let layout_update_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let variant = &layout.variant;
        let update_fn = &layout_update_fns[index];
        quote! {
            __LayoutMessage::#variant(message) => {
                let __AnyLayout::#variant(__state) = state else {
                    return ::core::option::Option::None;
                };
                let __cmd = #facade::call_update(#update_fn, __state, message, __ctx);
                ::core::option::Option::Some(__cmd.map_message(move |__m| AppMessage::Layout {
                    target,
                    message: __LayoutMessage::#variant(__m),
                }))
            }
        }
    });

    let layout_index_arms = layouts.iter().map(|layout| {
        let variant = &layout.variant;
        quote! {
            __LayoutMessage::#variant(_) => layouts
                .iter()
                .position(|layout| matches!(layout, __AnyLayout::#variant(_)))
        }
    });
    let layout_index_body = if layouts.is_empty() {
        quote!(match *message {})
    } else {
        quote! {
            match message {
                #(#layout_index_arms),*
            }
        }
    };

    let domain_update_arms = domains.iter().map(|domain| {
        let field = &domain.field;
        let state_ty = &domain.state_ty;
        let update_fn = &domain.update_fn;
        let variant = &domain.variant;
        quote! {
            SharedMessage::#variant(message) => {
                let __state: &mut #state_ty = &mut shared.#field;
                let __ctx = #facade::__private::DomainContext;
                let __cmd = #facade::call_update(#update_fn, __state, message, &__ctx);
                __cmd.map_message(|__m| AppMessage::Domain(SharedMessage::#variant(__m)))
            }
        }
    });
    let domain_update_body = if domains.is_empty() {
        quote!(match message {})
    } else {
        quote! {
            match message {
                #(#domain_update_arms),*
            }
        }
    };

    let split_upstream_arms = layouts
        .iter()
        .map(|layout| {
            let variant = &layout.variant;
            quote!(AppUpstream::#variant(__message) => #facade::__private::UpstreamParts::Layout(__LayoutMessage::#variant(__message)))
        })
        .chain(domains.iter().map(|domain| {
            let variant = &domain.variant;
            quote!(AppUpstream::#variant(__message) => #facade::__private::UpstreamParts::Domain(SharedMessage::#variant(__message)))
        }));
    let split_upstream_body = if upstream_variants.is_empty() {
        quote!(match upstream {})
    } else {
        quote! {
            match upstream {
                #(#split_upstream_arms),*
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

    let page_subscription_arms = routes.iter().enumerate().map(|(index, route)| {
        let page_variant = &route.variant;
        let subscriptions_fn = &page_subscription_fns[index];
        quote! {
            __AnyPage::#page_variant(__state) => {
                let __subscription = #facade::call_subscriptions(#subscriptions_fn, __state, __ctx);
                __subscription
                    .with(__instance_id)
                    .map(|(__target, __message)| AppMessage::Page {
                        target: __target,
                        message: __PageMessage::#page_variant(__message),
                    })
            }
        }
    });
    let layout_subscription_arms = layouts.iter().enumerate().map(|(index, layout)| {
        let layout_variant = &layout.variant;
        let subscriptions_fn = &layout_subscription_fns[index];
        quote! {
            __AnyLayout::#layout_variant(__state) => {
                let __subscription = #facade::call_subscriptions(#subscriptions_fn, __state, __ctx);
                __subscription
                    .with(__instance_id)
                    .map(|(__target, __message)| AppMessage::Layout {
                        target: __target,
                        message: __LayoutMessage::#layout_variant(__message),
                    })
            }
        }
    });
    let layout_subscription_body = if layouts.is_empty() {
        quote!(match *state {})
    } else {
        quote! {
            match state {
                #(#layout_subscription_arms),*
            }
        }
    };
    let domain_subscription_blocks = domains.iter().map(|domain| {
        let field = &domain.field;
        let subscriptions_fn = &domain.subscriptions_fn;
        let variant = &domain.variant;
        quote! {
            {
                let __ctx = #facade::__private::DomainContext;
                let __subscription = #facade::call_subscriptions(
                    #subscriptions_fn,
                    &shared.#field,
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

    let page_accessor_impls = routes.iter().enumerate().map(|(index, route)| {
        let accessor = &model.page_accessors[index];
        let variant = &route.variant;
        let page_ty = &route.page_ty;
        quote! {
            /// Borrow the active state for this page type, if mounted.
            pub fn #accessor(&self) -> ::core::option::Option<&#page_ty> {
                match self.__page() {
                    ::core::option::Option::Some(__AnyPage::#variant(__state)) => {
                        ::core::option::Option::Some(__state)
                    }
                    _ => ::core::option::Option::None,
                }
            }
        }
    });
    let layout_accessor_impls = layouts.iter().enumerate().map(|(index, layout)| {
        let accessor = &model.layout_accessors[index];
        let variant = &layout.variant;
        let layout_ty = &layout.layout_ty;
        quote! {
            /// Borrow the active state for this layout type, if mounted.
            pub fn #accessor(&self) -> ::core::option::Option<&#layout_ty> {
                self.__layouts().iter().find_map(|layout| match layout {
                    __AnyLayout::#variant(__state) => {
                        ::core::option::Option::Some(__state)
                    }
                    _ => ::core::option::Option::None,
                })
            }
        }
    });

    quote! {
        #[doc(hidden)]
        pub struct __SundaeAppSpec;

        impl #facade::__private::AppSpec for __SundaeAppSpec {
            type Shared = #shared_ty;
            type Route = Route;
            type Routes = Routes;
            type LayoutState = __AnyLayout;
            type PageState = __AnyPage;
            type RootMessage = RootMessage;
            type PageMessage = __PageMessage;
            type LayoutMessage = __LayoutMessage;
            type DomainMessage = SharedMessage;
            type Upstream = AppUpstream;
            type Message = AppMessage;
            type View<'a> = #facade::Element<'a, AppMessage>
            where
                Self: 'a;

            const OWNER_CHAIN: &'static [&'static str] = &[#(#owner_chain_literals),*];

            fn new_routes() -> Routes {
                Routes::new()
            }

            fn view<'a>(
                app: &'a #facade::__private::Runtime<Self>,
            ) -> ::core::option::Option<#facade::Element<'a, AppMessage>>
            where
                Self: 'a,
            {
                match app.__page() {
                    #(#view_arms,)*
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            }

            fn split_message(
                message: AppMessage,
            ) -> #facade::__private::AppMessageParts<
                RootMessage,
                __PageMessage,
                __LayoutMessage,
                SharedMessage,
            > {
                match message {
                    AppMessage::Root(__root) => {
                        #facade::__private::AppMessageParts::Root(__root)
                    }
                    AppMessage::Page { target, message } => {
                        #facade::__private::AppMessageParts::Page { target, message }
                    }
                    AppMessage::Layout { target, message } => {
                        #facade::__private::AppMessageParts::Layout { target, message }
                    }
                    AppMessage::Domain(__message) => {
                        #facade::__private::AppMessageParts::Domain(__message)
                    }
                }
            }

            fn split_root(
                message: RootMessage,
            ) -> #facade::__private::RootDispatch<__PageMessage, __LayoutMessage> {
                #split_root_body
            }

            fn split_upstream(
                upstream: AppUpstream,
            ) -> #facade::__private::UpstreamParts<__LayoutMessage, SharedMessage> {
                #split_upstream_body
            }

            fn owner_of(message: &AppMessage) -> &'static str {
                match message {
                    AppMessage::Root(__root) => __root.owner_name(),
                    AppMessage::Page { message, .. } => match message {
                        #(#owner_of_page_arms),*
                    },
                    AppMessage::Layout { message, .. } => #owner_of_layout_body,
                    AppMessage::Domain(__message) => #owner_of_domain_body,
                }
            }

            fn evaluate_guard(
                route: &Route,
                __ctx: &#facade::__private::AppContext<'_, Self>,
            ) -> Guard {
                match route {
                    #(#route_arms_for_guards),*
                }
            }

            fn init_layout(
                node_id: u32,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                __layout_instance_id: #facade::InstanceId,
            ) -> (__AnyLayout, #facade::Cmd<AppMessage>) {
                match node_id {
                    #(#layout_init_arms)*
                    _ => unreachable!("route chain referenced an unknown layout node"),
                }
            }

            fn init_page(
                route: &Route,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                __page_instance_id: #facade::InstanceId,
            ) -> (__AnyPage, #facade::Cmd<AppMessage>) {
                match route {
                    #(#page_init_arms),*
                }
            }

            fn update_page(
                state: &mut __AnyPage,
                message: __PageMessage,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                target: #facade::InstanceId,
            ) -> ::core::option::Option<#facade::Cmd<AppMessage>> {
                match message {
                    #(#page_update_arms),*
                }
            }

            fn layout_index_for_message(
                layouts: &[__AnyLayout],
                message: &__LayoutMessage,
            ) -> ::core::option::Option<usize> {
                #layout_index_body
            }

            fn update_layout(
                state: &mut __AnyLayout,
                message: __LayoutMessage,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                target: #facade::InstanceId,
            ) -> ::core::option::Option<#facade::Cmd<AppMessage>> {
                match message {
                    #(#layout_update_arms),*
                }
            }

            fn update_domain(
                shared: &mut #shared_ty,
                message: SharedMessage,
            ) -> #facade::Cmd<AppMessage> {
                #domain_update_body
            }

            fn subscribe_page(
                state: &__AnyPage,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                __instance_id: #facade::InstanceId,
            ) -> #facade::Subscription<AppMessage> {
                match state {
                    #(#page_subscription_arms),*
                }
            }

            fn subscribe_layout(
                state: &__AnyLayout,
                __ctx: &#facade::__private::AppContext<'_, Self>,
                __instance_id: #facade::InstanceId,
            ) -> #facade::Subscription<AppMessage> {
                #layout_subscription_body
            }

            fn subscribe_domains(
                shared: &#shared_ty,
            ) -> #facade::Subscription<AppMessage> {
                let mut __subscriptions: ::std::vec::Vec<
                    #facade::Subscription<AppMessage>,
                > = ::std::vec::Vec::new();
                #(#domain_subscription_blocks)*
                #facade::Subscription::batch(__subscriptions)
            }
        }

        /// The generated headless application runtime for this route table.
        pub struct App {
            inner: #facade::__private::Runtime<__SundaeAppSpec>,
        }

        impl App {
            /// Create an empty app with the route router and shared state.
            pub fn new(shared: #shared_ty) -> Self {
                Self {
                    inner: #facade::__private::Runtime::new(shared),
                }
            }

            #(#page_accessor_impls)*
            #(#layout_accessor_impls)*
        }

        impl ::core::ops::Deref for App {
            type Target = #facade::__private::Runtime<__SundaeAppSpec>;

            fn deref(&self) -> &Self::Target {
                &self.inner
            }
        }

        impl ::core::ops::DerefMut for App {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.inner
            }
        }

        impl #facade::__private::AppHandle for App {
            type Spec = __SundaeAppSpec;

            fn wrap(inner: #facade::__private::Runtime<__SundaeAppSpec>) -> Self {
                Self { inner }
            }
        }
    }
}
