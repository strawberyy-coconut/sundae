use std::collections::HashMap;

use proc_macro2::Span;
use sundae_routing::{InsertError, Pattern, Probe, Segment};
use syn::spanned::Spanned;
use syn::{Ident, LitStr, Path, Type};

use crate::ast::{DomainDecl, GuardAttr, ParamDecl, RawKind, RawNode, RoutesInput};
use crate::naming::{self, TypePathInfo};

pub(crate) struct Table {
    pub shared: Option<Type>,
    pub domains: Vec<DomainInfo>,
    pub routes: Vec<RouteInfo>,
    pub layouts: Vec<LayoutInfo>,
    pub root_children: Vec<MsgChild>,
    pub guard_paths: Vec<Path>,
}

pub(crate) struct DomainInfo {
    pub field: Ident,
    pub variant: Ident,
    pub name: String,
    pub state_ty: Path,
    pub message_ty: Path,
    pub update_fn: Path,
    pub subscriptions_fn: Path,
    pub span: Span,
}

pub(crate) struct RouteInfo {
    pub variant: Ident,
    pub page_ty: Path,
    pub page_module: Path,
    pub page_msg_ty: Path,
    pub full_path: String,
    pub fields: Vec<RouteField>,
    pub layout_chain: Vec<LayoutKey>,
    pub layout_indices: Vec<usize>,
    pub page_key: PageKey,
    pub guards: Vec<String>,
    pub guard_paths: Vec<Path>,
}

pub(crate) struct RouteField {
    pub ident: Ident,
    pub name: String,
    pub ty: FieldType,
}

pub(crate) enum FieldType {
    Typed(Box<Type>),
    PathTail,
}

pub(crate) struct LayoutKey {
    pub node_id: u32,
    pub captures: Vec<String>,
}

pub(crate) struct PageKey {
    pub node_id: u32,
    pub captures: Vec<String>,
}

pub(crate) struct LayoutInfo {
    pub node_id: u32,
    pub depth: u32,
    pub variant: Ident,
    pub node_msg: Ident,
    pub outlet_msg: Ident,
    pub layout_ty: Path,
    pub layout_module: Path,
    pub layout_msg_ty: Path,
    pub owner_name: String,
    pub children: Vec<MsgChild>,
}

pub(crate) struct MsgChild {
    pub variant: Ident,
    pub payload: ChildPayload,
}

pub(crate) enum ChildPayload {
    Page {
        message_ty: Path,
        owner_name: String,
    },
    Layout {
        node_msg: Ident,
        layout_index: usize,
    },
}

#[derive(Clone, Copy)]
enum Parent {
    Root,
    Layout(usize),
}

#[derive(Clone)]
struct CaptureBinding {
    name: String,
    ident: Ident,
    ty: Type,
}

#[derive(Clone)]
struct LayoutAncestor {
    node_id: u32,
    captures: Vec<String>,
}

#[derive(Clone)]
struct GuardRef {
    name: String,
    path: Path,
}

#[derive(Clone)]
struct Context {
    prefix: Pattern,
    captures: Vec<CaptureBinding>,
    layouts: Vec<LayoutAncestor>,
    layout_indices: Vec<usize>,
    guards: Vec<GuardRef>,
    parent: Parent,
}

pub(crate) fn validate(input: RoutesInput) -> syn::Result<Table> {
    if input.items.is_empty() {
        return Err(syn::Error::new(
            Span::call_site(),
            "route table must contain at least one page",
        ));
    }

    if !input.domains.is_empty() && input.shared.is_none() {
        let span = input
            .domains
            .first()
            .map(|domain| domain.span)
            .unwrap_or_else(Span::call_site);
        return Err(syn::Error::new(
            span,
            "domain declarations require a top-level `shared = Type;` declaration",
        ));
    }
    let domains = validate_domains(&input.domains)?;

    let mut builder = Builder::new();
    let context = Context {
        prefix: Pattern::root(),
        captures: Vec::new(),
        layouts: Vec::new(),
        layout_indices: Vec::new(),
        guards: Vec::new(),
        parent: Parent::Root,
    };
    builder.visit_children(&input.items, context)?;

    if builder.routes.is_empty() {
        return Err(syn::Error::new(
            Span::call_site(),
            "route table must contain at least one page",
        ));
    }

    let mut domain_variants: HashMap<String, Span> = HashMap::new();
    for domain in &domains {
        let variant_name = domain.variant.to_string();
        if let Some(previous) = domain_variants.insert(variant_name.clone(), domain.span) {
            let _ = previous;
            return Err(syn::Error::new(
                domain.span,
                format!(
                    "domain `{}` maps to generated variant `{variant_name}` which is already used by another domain",
                    domain.name
                ),
            ));
        }
        if builder.seen_variants.contains_key(&variant_name) {
            return Err(syn::Error::new(
                domain.span,
                format!(
                    "domain `{}` maps to generated variant `{variant_name}` which conflicts with a page or layout name",
                    domain.name
                ),
            ));
        }
    }

    Ok(Table {
        shared: input.shared,
        domains,
        routes: builder.routes,
        layouts: builder.layouts,
        root_children: builder.root_children,
        guard_paths: builder.guard_paths,
    })
}

struct Builder {
    probe: Probe,
    probe_sources: HashMap<String, String>,
    routes: Vec<RouteInfo>,
    layouts: Vec<LayoutInfo>,
    root_children: Vec<MsgChild>,
    guard_paths: Vec<Path>,
    next_node_id: u32,
    seen_variants: HashMap<String, Span>,
    seen_types: HashMap<String, Span>,
    seen_page_modules: HashMap<String, Span>,
    seen_layout_modules: HashMap<String, Span>,
}

impl Builder {
    fn new() -> Self {
        let mut seen_types = HashMap::new();
        let call_site = Span::call_site();
        seen_types.insert("Route".to_owned(), call_site);
        seen_types.insert("Routes".to_owned(), call_site);
        seen_types.insert("RootMessage".to_owned(), call_site);
        seen_types.insert("Guard".to_owned(), call_site);
        seen_types.insert("App".to_owned(), call_site);
        seen_types.insert("AppMessage".to_owned(), call_site);
        seen_types.insert("AppUpstream".to_owned(), call_site);
        seen_types.insert("SharedMessage".to_owned(), call_site);
        Self {
            probe: Probe::new(),
            probe_sources: HashMap::new(),
            routes: Vec::new(),
            layouts: Vec::new(),
            root_children: Vec::new(),
            guard_paths: Vec::new(),
            next_node_id: 0,
            seen_variants: HashMap::new(),
            seen_types,
            seen_page_modules: HashMap::new(),
            seen_layout_modules: HashMap::new(),
        }
    }

    fn alloc_node_id(&mut self) -> u32 {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    fn claim_variant(&mut self, name: &str, span: Span) -> syn::Result<()> {
        if self.seen_variants.insert(name.to_owned(), span).is_some() {
            return Err(syn::Error::new(
                span,
                format!("generated name `{name}` is used by more than one page or layout"),
            ));
        }
        Ok(())
    }

    fn claim_type(&mut self, name: &str, span: Span) -> syn::Result<()> {
        if self.seen_types.insert(name.to_owned(), span).is_some() {
            return Err(syn::Error::new(
                span,
                format!("generated type `{name}` conflicts with another generated item"),
            ));
        }
        Ok(())
    }

    fn record_guards(&mut self, guards: &[GuardAttr]) {
        self.guard_paths
            .extend(guards.iter().map(|guard| guard.path.clone()));
    }

    fn push_child(&mut self, parent: Parent, child: MsgChild) {
        match parent {
            Parent::Root => self.root_children.push(child),
            Parent::Layout(index) => self.layouts[index].children.push(child),
        }
    }

    fn visit_children(&mut self, children: &[RawNode], context: Context) -> syn::Result<()> {
        for child in children {
            self.visit_node(child, context.clone())?;
        }
        Ok(())
    }

    fn visit_node(&mut self, node: &RawNode, context: Context) -> syn::Result<()> {
        match &node.kind {
            RawKind::Scope { path } => self.visit_scope(node, path, context),
            RawKind::Layout { ty } => self.visit_layout(node, ty, context),
            RawKind::Page { path, ty } => self.visit_page(node, path, ty, context),
        }
    }

    fn visit_scope(&mut self, node: &RawNode, path: &LitStr, context: Context) -> syn::Result<()> {
        let pattern = Pattern::parse_prefix(&path.value())
            .map_err(|error| syn::Error::new(path.span(), error.to_string()))?;
        let bindings = validate_params(path, &pattern, &node.params, false)?;
        let prefix = context
            .prefix
            .join(&pattern)
            .map_err(|error| syn::Error::new(path.span(), error.to_string()))?;

        let mut captures = context.captures.clone();
        captures.extend(bindings);
        let mut guards = context.guards.clone();
        append_guards(&mut guards, &node.guards);
        self.record_guards(&node.guards);

        let before = self.routes.len();
        let next = Context {
            prefix,
            captures,
            layouts: context.layouts.clone(),
            layout_indices: context.layout_indices.clone(),
            guards,
            parent: context.parent,
        };
        self.visit_children(&node.children, next)?;
        if self.routes.len() == before {
            return Err(syn::Error::new(
                node.keyword_span,
                format!("scope `{}` contains no pages", path.value()),
            ));
        }
        Ok(())
    }

    fn visit_layout(&mut self, node: &RawNode, ty: &Path, context: Context) -> syn::Result<()> {
        let info = naming::type_path_info(ty, "layout")?;
        let type_key = naming::path_to_string(ty);
        if self.seen_layout_modules.contains_key(&type_key) {
            return Err(syn::Error::new(
                ty.span(),
                format!(
                    "layout type `{type_key}` is already mounted; each layout type may be mounted once"
                ),
            ));
        }
        self.seen_layout_modules.insert(type_key, ty.span());
        self.claim_variant(&info.base_name, ty.span())?;
        let node_msg = Ident::new(&format!("{}NodeMessage", info.base_name), ty.span());
        let outlet_msg = Ident::new(&format!("{}OutletMessage", info.base_name), ty.span());
        self.claim_type(&node_msg.to_string(), ty.span())?;
        self.claim_type(&outlet_msg.to_string(), ty.span())?;

        let index = self.layouts.len();
        let variant = Ident::new(&info.base_name, ty.span());
        let node_id = self.alloc_node_id();
        let depth = context.layouts.len() as u32 + 1;
        self.layouts.push(LayoutInfo {
            node_id,
            depth,
            variant: variant.clone(),
            node_msg: node_msg.clone(),
            outlet_msg,
            layout_ty: ty.clone(),
            layout_module: info.module,
            layout_msg_ty: info.message_ty,
            owner_name: info.owner_name,
            children: Vec::new(),
        });
        self.push_child(
            context.parent,
            MsgChild {
                variant,
                payload: ChildPayload::Layout {
                    node_msg,
                    layout_index: index,
                },
            },
        );

        let mut layouts = context.layouts.clone();
        layouts.push(LayoutAncestor {
            node_id,
            captures: context
                .captures
                .iter()
                .map(|capture| capture.name.clone())
                .collect(),
        });
        let mut guards = context.guards.clone();
        append_guards(&mut guards, &node.guards);
        self.record_guards(&node.guards);

        let before = self.routes.len();
        let mut layout_indices = context.layout_indices.clone();
        layout_indices.push(index);
        let next = Context {
            prefix: context.prefix,
            captures: context.captures,
            layouts,
            layout_indices,
            guards,
            parent: Parent::Layout(index),
        };
        self.visit_children(&node.children, next)?;
        if self.routes.len() == before {
            return Err(syn::Error::new(
                node.keyword_span,
                "layout block contains no pages",
            ));
        }
        Ok(())
    }

    fn visit_page(
        &mut self,
        node: &RawNode,
        path: &LitStr,
        ty: &Path,
        context: Context,
    ) -> syn::Result<()> {
        let info: TypePathInfo = naming::type_path_info(ty, "page")?;
        let type_key = naming::path_to_string(ty);
        if self.seen_page_modules.contains_key(&type_key) {
            return Err(syn::Error::new(
                ty.span(),
                format!(
                    "page type `{type_key}` is already mounted; the first version permits one mount per page type"
                ),
            ));
        }
        self.seen_page_modules.insert(type_key, ty.span());
        self.claim_variant(&info.base_name, ty.span())?;

        let pattern = Pattern::parse(&path.value())
            .map_err(|error| syn::Error::new(path.span(), error.to_string()))?;
        let bindings = validate_params(path, &pattern, &node.params, true)?;
        let full = context
            .prefix
            .join(&pattern)
            .map_err(|error| syn::Error::new(path.span(), error.to_string()))?;

        let mut fields: Vec<RouteField> = context
            .captures
            .iter()
            .map(|capture| RouteField {
                ident: capture.ident.clone(),
                name: capture.name.clone(),
                ty: FieldType::Typed(Box::new(capture.ty.clone())),
            })
            .collect();
        for binding in bindings {
            fields.push(RouteField {
                ident: binding.ident,
                name: binding.name,
                ty: FieldType::Typed(Box::new(binding.ty)),
            });
        }
        if let Some(wildcard) = pattern.wildcard() {
            let ident = naming::capture_ident(wildcard, path.span())?;
            fields.push(RouteField {
                ident,
                name: wildcard.to_owned(),
                ty: FieldType::PathTail,
            });
        }

        let pattern_string = full.as_str().to_owned();
        if let Err(error) = self.probe.insert(&full) {
            let message = match error {
                InsertError::Conflict { with } => {
                    let earlier = self
                        .probe_sources
                        .get(&with)
                        .cloned()
                        .unwrap_or_else(|| with.clone());
                    format!("route `{pattern_string}` conflicts with earlier route `{earlier}`")
                }
                InsertError::Invalid { reason } => {
                    format!("route `{pattern_string}` is invalid: {reason}")
                }
            };
            return Err(syn::Error::new(path.span(), message));
        }
        self.probe_sources
            .insert(pattern_string.clone(), pattern_string.clone());

        let mut guards = context.guards.clone();
        append_guards(&mut guards, &node.guards);
        self.record_guards(&node.guards);

        let page_node_id = self.alloc_node_id();
        let layout_chain = context
            .layouts
            .iter()
            .map(|layout| LayoutKey {
                node_id: layout.node_id,
                captures: layout.captures.clone(),
            })
            .collect();
        let page_key = PageKey {
            node_id: page_node_id,
            captures: fields.iter().map(|field| field.name.clone()).collect(),
        };
        let variant = Ident::new(&info.base_name, ty.span());

        let guard_paths: Vec<Path> = guards.iter().map(|guard| guard.path.clone()).collect();
        let guard_names: Vec<String> = guards.iter().map(|guard| guard.name.clone()).collect();
        self.routes.push(RouteInfo {
            variant: variant.clone(),
            page_ty: ty.clone(),
            page_module: info.module.clone(),
            page_msg_ty: info.message_ty.clone(),
            full_path: pattern_string,
            fields,
            layout_chain,
            layout_indices: context.layout_indices.clone(),
            page_key,
            guards: guard_names,
            guard_paths,
        });
        self.push_child(
            context.parent,
            MsgChild {
                variant,
                payload: ChildPayload::Page {
                    message_ty: info.message_ty,
                    owner_name: info.owner_name,
                },
            },
        );
        Ok(())
    }
}

fn validate_params(
    path: &LitStr,
    pattern: &Pattern,
    params: &[ParamDecl],
    is_page: bool,
) -> syn::Result<Vec<CaptureBinding>> {
    let mut seen_params: HashMap<String, Span> = HashMap::new();
    for param in params {
        let key = naming::ident_key(&param.name);
        if seen_params.insert(key.clone(), param.name.span()).is_some() {
            return Err(syn::Error::new(
                param.name.span(),
                format!("capture `{key}` is declared more than once in `params`"),
            ));
        }
    }

    let wildcard = if is_page { pattern.wildcard() } else { None };
    let named: Vec<&str> = pattern
        .segments()
        .iter()
        .filter_map(|segment| match segment {
            Segment::Capture(name) => Some(name.as_str()),
            Segment::Static(_) | Segment::Wildcard(_) => None,
        })
        .collect();

    for name in &named {
        if !seen_params.contains_key(*name) {
            return Err(syn::Error::new(
                path.span(),
                format!(
                    "capture `{name}` in `{}` must be typed in `params {{ {name}: Type }}`",
                    pattern.as_str()
                ),
            ));
        }
    }

    for param in params {
        let key = naming::ident_key(&param.name);
        if wildcard == Some(key.as_str()) {
            return Err(syn::Error::new(
                param.name.span(),
                format!(
                    "catch-all capture `{key}` is implicitly typed as `PathTail` and must not be declared in `params`"
                ),
            ));
        }
        if !named.contains(&key.as_str()) {
            return Err(syn::Error::new(
                param.name.span(),
                format!(
                    "parameter `{key}` is not a capture in `{}`",
                    pattern.as_str()
                ),
            ));
        }
    }

    let mut bindings = Vec::with_capacity(named.len());
    for name in named {
        let param = params
            .iter()
            .find(|param| naming::ident_key(&param.name) == name)
            .expect("capture presence validated above");
        let ident = naming::capture_ident(name, param.name.span())?;
        bindings.push(CaptureBinding {
            name: name.to_owned(),
            ident,
            ty: param.ty.clone(),
        });
    }
    Ok(bindings)
}

fn append_guards(guards: &mut Vec<GuardRef>, attrs: &[GuardAttr]) {
    for attr in attrs {
        guards.push(GuardRef {
            name: naming::path_to_string(&attr.path),
            path: attr.path.clone(),
        });
    }
}

fn validate_domains(declarations: &[DomainDecl]) -> syn::Result<Vec<DomainInfo>> {
    let mut domains = Vec::with_capacity(declarations.len());
    let mut fields: HashMap<String, Span> = HashMap::new();
    let mut modules: HashMap<String, Span> = HashMap::new();
    for declaration in declarations {
        let field_name = naming::ident_key(&declaration.field);
        if fields
            .insert(field_name.clone(), declaration.field.span())
            .is_some()
        {
            return Err(syn::Error::new(
                declaration.field.span(),
                format!("domain field `{field_name}` is declared more than once"),
            ));
        }
        if declaration.module.segments.is_empty() {
            return Err(syn::Error::new(
                declaration.span,
                "domain declaration requires a module path",
            ));
        }
        for segment in &declaration.module.segments {
            if !matches!(segment.arguments, syn::PathArguments::None) {
                return Err(syn::Error::new(
                    segment.span(),
                    "domain module path must not contain generic arguments",
                ));
            }
        }
        let module_key = naming::path_to_string(&declaration.module);
        if modules
            .insert(module_key.clone(), declaration.span)
            .is_some()
        {
            return Err(syn::Error::new(
                declaration.span,
                format!("domain module `{module_key}` is declared more than once"),
            ));
        }
        let variant = Ident::new(&naming::upper_camel(&field_name), declaration.field.span());
        domains.push(DomainInfo {
            field: declaration.field.clone(),
            variant,
            name: field_name,
            state_ty: naming::append_path(&declaration.module, "State"),
            message_ty: naming::append_path(&declaration.module, "Message"),
            update_fn: naming::append_path(&declaration.module, "update"),
            subscriptions_fn: naming::append_path(&declaration.module, "subscriptions"),
            span: declaration.field.span(),
        });
    }
    Ok(domains)
}
