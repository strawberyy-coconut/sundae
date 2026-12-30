use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::{Ident, Path, PathArguments, PathSegment};

pub(crate) struct TypePathInfo {
    /// The module containing the state type and its lifecycle functions.
    pub module: Path,
    /// The `Message` type in that module.
    pub message_ty: Path,
    /// Camel-cased unique base name used for route variants and wrappers.
    pub base_name: String,
    /// Human-readable type path used in owner diagnostics.
    pub owner_name: String,
}

pub(crate) fn ident_key(ident: &Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_owned()
}

pub(crate) fn capture_ident(name: &str, span: Span) -> syn::Result<Ident> {
    if matches!(name, "_" | "self" | "Self" | "super" | "crate") {
        return Err(syn::Error::new(
            span,
            format!("capture `{name}` cannot be used as a route field name"),
        ));
    }
    match syn::parse_str::<Ident>(name) {
        Ok(ident) => Ok(Ident::new(&ident.to_string(), span)),
        Err(_) => Ok(Ident::new_raw(name, span)),
    }
}

pub(crate) fn path_to_string(path: &Path) -> String {
    let mut rendered = String::new();
    if path.leading_colon.is_some() {
        rendered.push_str("::");
    }
    for (index, segment) in path.segments.iter().enumerate() {
        if index > 0 {
            rendered.push_str("::");
        }
        rendered.push_str(&ident_key(&segment.ident));
    }
    rendered
}

pub(crate) fn type_path_info(path: &Path, kind: &str) -> syn::Result<TypePathInfo> {
    let segments: Vec<&PathSegment> = path.segments.iter().collect();
    if segments.len() < 2 {
        return Err(syn::Error::new(
            path.span(),
            format!("{kind} must be written as a module path plus type, such as `home::Page`"),
        ));
    }
    for segment in &segments {
        if !matches!(segment.arguments, PathArguments::None) {
            return Err(syn::Error::new(
                segment.span(),
                format!("{kind} path must not contain generic arguments"),
            ));
        }
    }

    let type_ident = segments.last().expect("length checked above").ident.clone();
    let mut module = Path {
        leading_colon: path.leading_colon,
        segments: syn::punctuated::Punctuated::new(),
    };
    for segment in &segments[..segments.len() - 1] {
        module.segments.push((*segment).clone());
    }

    let mut message_ty = module.clone();
    message_ty
        .segments
        .push(PathSegment::from(Ident::new("Message", type_ident.span())));

    Ok(TypePathInfo {
        module,
        message_ty,
        base_name: camel_name(path)?,
        owner_name: path_to_string(path),
    })
}

pub(crate) fn append_path(path: &Path, segment: &str) -> Path {
    // Point generated sibling lookups (for example `home::init` or
    // `notebook::update`) at the module named in the route declaration so
    // missing lifecycle functions diagnose the declaration, not the whole
    // `routes!` invocation.
    let span = path
        .segments
        .last()
        .map(|segment| segment.ident.span())
        .unwrap_or_else(Span::call_site);
    let mut result = path.clone();
    result
        .segments
        .push(PathSegment::from(Ident::new(segment, span)));
    result
}

pub(crate) fn upper_camel(name: &str) -> String {
    let mut out = String::new();
    for part in name.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

pub(crate) fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.extend(character.to_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

pub(crate) fn camel_name(path: &Path) -> syn::Result<String> {
    let mut words: Vec<String> = Vec::new();
    for (index, segment) in path.segments.iter().enumerate() {
        let raw = ident_key(&segment.ident);
        if index == 0 && matches!(raw.as_str(), "crate" | "self" | "super") {
            continue;
        }
        let word = camel_word(&raw);
        if word.is_empty() {
            return Err(syn::Error::new(
                segment.span(),
                "route module path contains an empty name segment",
            ));
        }
        if words
            .last()
            .is_some_and(|previous| previous.eq_ignore_ascii_case(&word))
        {
            continue;
        }
        words.push(word);
    }
    if words.is_empty() {
        return Err(syn::Error::new(
            path.span(),
            "cannot derive a route name from this path",
        ));
    }
    Ok(words.concat())
}

fn camel_word(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}
