use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::Ident;

use crate::naming;
use crate::validate::{ChildPayload, LayoutInfo, MsgChild, RouteInfo};

pub(super) fn route_pattern_with_fields(route: &RouteInfo) -> TokenStream {
    let variant = &route.variant;
    if route.fields.is_empty() {
        quote!(Route::#variant)
    } else {
        let idents = route.fields.iter().map(|field| &field.ident);
        quote!(Route::#variant { #(#idents),* })
    }
}

pub(super) fn render_root_dispatch(
    children: &[MsgChild],
    layouts: &[LayoutInfo],
    facade: &TokenStream,
) -> Vec<TokenStream> {
    render_dispatch_arms(children, layouts, quote!(RootMessage), facade)
}

fn render_dispatch_arms(
    children: &[MsgChild],
    layouts: &[LayoutInfo],
    enum_path: TokenStream,
    facade: &TokenStream,
) -> Vec<TokenStream> {
    children
        .iter()
        .map(|child| {
            let variant = &child.variant;
            let pattern = quote!(#enum_path::#variant(__node));
            match &child.payload {
                ChildPayload::Page { .. } => {
                    quote! {
                        #pattern => #facade::__private::RootDispatch::Page(
                            __PageMessage::#variant(__node)
                        ),
                    }
                }
                ChildPayload::Layout {
                    node_msg,
                    layout_index,
                } => {
                    let layout = &layouts[*layout_index];
                    let layout_variant = &layout.variant;
                    let outlet_msg = &layout.outlet_msg;
                    let child_arms = render_dispatch_arms(
                        &layout.children,
                        layouts,
                        quote!(#outlet_msg),
                        facade,
                    );
                    quote! {
                        #pattern => match __node {
                            #node_msg::Layout(__message) => {
                                #facade::__private::RootDispatch::Layout(
                                    __LayoutMessage::#layout_variant(__message)
                                )
                            }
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

pub(super) fn build_view_chain(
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
                #facade::call_view(#page_view_fn, __page_state, app),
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
                    #facade::call_outlet_view(#layout_view_fn, __layout_state, #expr, app),
                );
        };
        let slot = k;
        expr = quote! {
            {
                let __layout_state = match &app.__layouts()[#slot] {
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
