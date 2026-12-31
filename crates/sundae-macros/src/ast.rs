use proc_macro2::Span;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Ident, LitStr, Path, Token, Type, braced, bracketed, parenthesized};

pub(crate) mod kw {
    syn::custom_keyword!(root);
    syn::custom_keyword!(layout);
}

/// The parsed body of one `routes!` invocation.
pub(crate) struct RoutesInput {
    pub root: Option<RootDecl>,
    pub items: Vec<RawNode>,
}

pub(crate) struct RootDecl {
    pub module: Path,
    pub span: Span,
}

impl Parse for RoutesInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut root = None;
        let mut items = Vec::new();
        while !input.is_empty() {
            if input.peek(kw::root) {
                if root.is_some() {
                    return Err(input.error("`root` is declared more than once"));
                }
                let keyword: kw::root = input.parse()?;
                let span = keyword.span();
                let module: Path = input.parse()?;
                let content;
                braced!(content in input);
                items = parse_children_body(&content)?;
                root = Some(RootDecl { module, span });
            } else {
                items.push(parse_node(input)?);
                consume_optional_comma(input)?;
            }
        }
        Ok(Self { root, items })
    }
}

fn consume_optional_comma(input: ParseStream) -> syn::Result<()> {
    if input.peek(Token![,]) {
        input.parse::<Token![,]>()?;
    } else if input.peek(Token![;]) {
        return Err(input.error("route entries are separated by commas, not semicolons"));
    }
    Ok(())
}

fn parse_children_body(input: ParseStream) -> syn::Result<Vec<RawNode>> {
    let mut children = Vec::new();
    while !input.is_empty() {
        children.push(parse_node(input)?);
        consume_optional_comma(input)?;
    }
    Ok(children)
}

pub(crate) struct RawNode {
    pub kind: RawKind,
    pub params: Vec<ParamDecl>,
    pub guards: Vec<GuardAttr>,
    pub children: Vec<RawNode>,
    /// Span of the construct keyword or path (used for structural diagnostics).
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
        return parse_path_node(input);
    }
    if input.peek(kw::layout) {
        return parse_layout(input);
    }
    Err(input.error("expected `layout` or a path string route entry"))
}

fn parse_params(input: ParseStream) -> syn::Result<Vec<ParamDecl>> {
    let content;
    parenthesized!(content in input);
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
        if !content.is_empty() {
            return Err(content.error("each `[guard = path]` attribute admits exactly one guard"));
        }
        guards.push(GuardAttr { path });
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
    parse_children_body(&content)
}

fn parse_path_node(input: ParseStream) -> syn::Result<RawNode> {
    let path: LitStr = input.parse()?;
    let keyword_span = path.span();
    let params = if input.peek(syn::token::Paren) {
        parse_params(input)?
    } else {
        Vec::new()
    };
    let guards = parse_attributes(input)?;
    if input.peek(Token![=>]) {
        input.parse::<Token![=>]>()?;
        let ty: Path = input.parse()?;
        return Ok(RawNode {
            kind: RawKind::Page { path, ty },
            params,
            guards,
            children: Vec::new(),
            keyword_span,
        });
    }
    if input.peek(syn::token::Brace) {
        let children = parse_children(input)?;
        return Ok(RawNode {
            kind: RawKind::Scope { path },
            params,
            guards,
            children,
            keyword_span,
        });
    }
    Err(input.error("expected `=>` for a page entry or `{ ... }` for a path scope"))
}

fn parse_layout(input: ParseStream) -> syn::Result<RawNode> {
    let keyword: kw::layout = input.parse()?;
    let keyword_span = keyword.span();
    let ty: Path = input.parse()?;
    if input.peek(syn::token::Paren) {
        return Err(input.error(
            "layout blocks cannot declare capture bindings; declare captures on a path scope or page entry",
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
