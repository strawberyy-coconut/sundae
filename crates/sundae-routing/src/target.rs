use crate::PathError;

/// A lookup target split into its path, query, and fragment.
///
/// Only the path participates in route matching and identity. The raw query
/// and fragment are returned without their `?` and `#` markers so the router
/// can preserve them as route context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target<'a> {
    /// The path portion of the target.
    pub path: &'a str,
    /// The raw query string, without the leading `?`.
    pub query: Option<&'a str>,
    /// The raw fragment, without the leading `#`.
    pub fragment: Option<&'a str>,
}

/// Split a target into path, query, and fragment.
///
/// A fragment starts at the first `#`; a query starts at the first `?` before
/// the fragment. Both are kept verbatim. The path is not validated here.
pub fn split_target(target: &str) -> Target<'_> {
    let (before_fragment, fragment) = match target.split_once('#') {
        Some((head, fragment)) => (head, Some(fragment)),
        None => (target, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_fragment, None),
    };
    Target {
        path,
        query,
        fragment,
    }
}

/// Normalize a lookup path for matching.
///
/// The path must be absolute and must contain no query, fragment, duplicate
/// separator, or empty segment. A trailing slash is removed except for the
/// root path `/`.
pub fn normalize_path(path: &str) -> Result<String, PathError> {
    if path.is_empty() {
        return Err(PathError::Empty);
    }
    if !path.starts_with('/') {
        return Err(PathError::MissingLeadingSlash);
    }
    if let Some(c) = path.chars().find(|c| matches!(c, '?' | '#')) {
        return Err(PathError::ForbiddenCharacter(c));
    }
    if path == "/" {
        return Ok("/".to_owned());
    }
    if path.starts_with("//") || path.ends_with("//") || path.contains("//") {
        return Err(PathError::DuplicateSeparator);
    }

    let body = path.strip_prefix('/').unwrap_or(path);
    let body = body.strip_suffix('/').unwrap_or(body);
    if body.is_empty() {
        return Err(PathError::DuplicateSeparator);
    }
    if body.split('/').any(str::is_empty) {
        return Err(PathError::DuplicateSeparator);
    }

    let mut normalized = String::with_capacity(body.len() + 1);
    normalized.push('/');
    normalized.push_str(body);
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_target() {
        assert_eq!(
            split_target("/users/1?tab=posts#top"),
            Target {
                path: "/users/1",
                query: Some("tab=posts"),
                fragment: Some("top"),
            }
        );
        assert_eq!(
            split_target("/users/1#a?b"),
            Target {
                path: "/users/1",
                query: None,
                fragment: Some("a?b"),
            }
        );
        assert_eq!(
            split_target("/users/1"),
            Target {
                path: "/users/1",
                query: None,
                fragment: None,
            }
        );
    }

    #[test]
    fn normalizes_lookup_paths() {
        assert_eq!(normalize_path("/").unwrap(), "/");
        assert_eq!(normalize_path("/users").unwrap(), "/users");
        assert_eq!(normalize_path("/users/").unwrap(), "/users");
        assert_eq!(normalize_path("/users/1/posts").unwrap(), "/users/1/posts");
    }

    #[test]
    fn rejects_malformed_lookup_paths() {
        assert_eq!(normalize_path(""), Err(PathError::Empty));
        assert_eq!(normalize_path("users"), Err(PathError::MissingLeadingSlash));
        assert_eq!(normalize_path("//"), Err(PathError::DuplicateSeparator));
        assert_eq!(
            normalize_path("/users//posts"),
            Err(PathError::DuplicateSeparator)
        );
        assert_eq!(
            normalize_path("/users//"),
            Err(PathError::DuplicateSeparator)
        );
        assert_eq!(
            normalize_path("/users?x=1"),
            Err(PathError::ForbiddenCharacter('?'))
        );
    }
}
