use proc_macro2::Span;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Ident, LitStr, Path, Token, Type, braced, bracketed};

pub(crate) mod kw {
    syn::custom_keyword!(scope);
    syn::custom_keyword!(layout);
    syn::custom_keyword!(params);
    syn::custom_keyword!(shared);
    syn::custom_keyword!(domain);
}

/// The parsed body of one `routes!` invocation.
pub(crate) struct RoutesInput {
    pub shared: Option<Type>,
    pub domains: Vec<DomainDecl>,
    pub items: Vec<RawNode>,
}

pub(crate) struct DomainDecl {
    pub field: Ident,
    pub module: Path,
    pub span: Span,
}

impl Parse for RoutesInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut shared: Option<Type> = None;
        let mut domains = Vec::new();
        let mut items = Vec::new();
        while !input.is_empty() {
            if input.peek(kw::shared) {
                let keyword: kw::shared = input.parse()?;
                if shared.is_some() {
                    return Err(syn::Error::new(
                        keyword.span(),
                        "`shared` is declared more than once",
                    ));
                }
                input.parse::<Token![=]>()?;
                let ty: Type = input.parse()?;
                shared = Some(ty);
            } else if input.peek(kw::domain) {
                let keyword: kw::domain = input.parse()?;
                let field: Ident = input.parse()?;
                input.parse::<Token![=]>()?;
                let module: Path = input.parse()?;
                domains.push(DomainDecl {
                    field,
                    module,
                    span: keyword.span(),
                });
            } else {
                items.push(parse_node(input)?);
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else if input.peek(Token![;]) {
                input.parse::<Token![;]>()?;
            }
        }
        Ok(Self {
            shared,
            domains,
            items,
        })
    }
}

pub(crate) struct RawNode {
    pub kind: RawKind,
    pub params: Vec<ParamDecl>,
    pub guards: Vec<GuardAttr>,
    pub children: Vec<RawNode>,
    /// Span of the construct keyword (used for structural diagnostics).
    pub keyword_span: Span,
}

pub(crate) enum RawKind {
    Scope { path: LitStr },
    Layout { ty: Path },
    Page { path: LitStr, ty: Path },
}

pub(crate) struct ParamDecl {
    pub name: Ident,
    pub ty: Type,
}

pub(crate) struct GuardAttr {
    pub path: Path,
}

fn parse_node(input: ParseStream) -> syn::Result<RawNode> {
    if input.peek(LitStr) {
        return parse_page(input);
    }
    if input.peek(kw::scope) {
        return parse_scope(input);
    }
    if input.peek(kw::layout) {
        return parse_layout(input);
    }
    Err(input.error("expected `scope`, `layout`, or a path string page entry"))
}

fn parse_params(input: ParseStream) -> syn::Result<Vec<ParamDecl>> {
    let content;
    braced!(content in input);
    let mut params = Vec::new();
    while !content.is_empty() {
        let name: Ident = content.parse()?;
        content.parse::<Token![:]>()?;
        let ty: Type = content.parse()?;
        params.push(ParamDecl { name, ty });
        if content.is_empty() {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    Ok(params)
}

fn parse_attributes(input: ParseStream) -> syn::Result<Vec<GuardAttr>> {
    let mut guards = Vec::new();
    if input.peek(Token![#]) {
        return Err(syn::Error::new(
            input.span(),
            "route attributes use `[guard = path]`, not `#[...]`",
        ));
    }
    while input.peek(syn::token::Bracket) {
        let content;
        bracketed!(content in input);
        if content.is_empty() {
            return Err(content.error("expected `guard = path`"));
        }
        loop {
            let key: Ident = content.parse()?;
            if key != "guard" {
                return Err(syn::Error::new(
                    key.span(),
                    format!("unknown route attribute `{key}`; only `guard = path` is supported"),
                ));
            }
            content.parse::<Token![=]>()?;
            let path: Path = content.parse()?;
            validate_guard_path(&path)?;
            guards.push(GuardAttr { path });
            if content.is_empty() {
                break;
            }
            content.parse::<Token![,]>()?;
        }
    }
    Ok(guards)
}

fn validate_guard_path(path: &Path) -> syn::Result<()> {
    for segment in &path.segments {
        if !matches!(segment.arguments, syn::PathArguments::None) {
            return Err(syn::Error::new(
                segment.span(),
                "guard must be a plain function path without generic arguments",
            ));
        }
    }
    Ok(())
}

fn parse_children(input: ParseStream) -> syn::Result<Vec<RawNode>> {
    let content;
    braced!(content in input);
    let mut children = Vec::new();
    while !content.is_empty() {
        children.push(parse_node(&content)?);
        if content.peek(Token![,]) {
            content.parse::<Token![,]>()?;
        } else if content.peek(Token![;]) {
            content.parse::<Token![;]>()?;
        }
    }
    Ok(children)
}

fn parse_scope(input: ParseStream) -> syn::Result<RawNode> {
    let keyword: kw::scope = input.parse()?;
    let keyword_span = keyword.span();
    let path: LitStr = input.parse()?;
    let params = if input.peek(kw::params) {
        input.parse::<kw::params>()?;
        parse_params(input)?
    } else {
        Vec::new()
    };
    let guards = parse_attributes(input)?;
    let children = parse_children(input)?;
    Ok(RawNode {
        kind: RawKind::Scope { path },
        params,
        guards,
        children,
        keyword_span,
    })
}

fn parse_layout(input: ParseStream) -> syn::Result<RawNode> {
    let keyword: kw::layout = input.parse()?;
    let keyword_span = keyword.span();
    let ty: Path = input.parse()?;
    if input.peek(kw::params) {
        return Err(input.error(
            "layout blocks cannot declare params; declare captures on a scope or page entry",
        ));
    }
    let guards = parse_attributes(input)?;
    let children = parse_children(input)?;
    Ok(RawNode {
        kind: RawKind::Layout { ty },
        params: Vec::new(),
        guards,
        children,
        keyword_span,
    })
}

fn parse_page(input: ParseStream) -> syn::Result<RawNode> {
    let path: LitStr = input.parse()?;
    let keyword_span = path.span();
    let params = if input.peek(kw::params) {
        input.parse::<kw::params>()?;
        parse_params(input)?
    } else {
        Vec::new()
    };
    let guards = parse_attributes(input)?;
    input.parse::<Token![=>]>()?;
    let ty: Path = input.parse()?;
    Ok(RawNode {
        kind: RawKind::Page { path, ty },
        params,
        guards,
        children: Vec::new(),
        keyword_span,
    })
}
