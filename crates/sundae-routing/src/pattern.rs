use std::fmt;

use crate::{PathError, PathTail, ReverseError};

/// One segment of a parsed route pattern.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    /// Literal segment text.
    Static(String),
    /// A full-segment named capture, written `{name}`.
    Capture(String),
    /// A trailing catch-all capture, written `{*name}`.
    Wildcard(String),
}

impl Segment {
    /// The capture name for dynamic segments, or `None` for static text.
    pub fn capture_name(&self) -> Option<&str> {
        match self {
            Self::Static(_) => None,
            Self::Capture(name) | Self::Wildcard(name) => Some(name),
        }
    }

    fn write_matchit(&self, out: &mut String) {
        match self {
            Self::Static(text) => out.push_str(text),
            Self::Capture(name) => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            Self::Wildcard(name) => {
                out.push_str("{*");
                out.push_str(name);
                out.push('}');
            }
        }
    }
}

/// A validated Sundae path pattern.
///
/// Patterns use a restricted subset of matchit's grammar: static segments,
/// full-segment `{name}` captures, and a final `{*rest}` catch-all. The
/// normalized string always starts with `/`, never has a trailing `/` except
/// for the root pattern `/`, and has no duplicate separators.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pattern {
    segments: Vec<Segment>,
    normalized: String,
}

impl Pattern {
    /// Parse a page-entry pattern. A trailing catch-all is allowed.
    pub fn parse(input: &str) -> Result<Self, PathError> {
        Self::parse_with(input, true)
    }

    /// Parse a scope prefix. Catch-alls are rejected.
    pub fn parse_prefix(input: &str) -> Result<Self, PathError> {
        Self::parse_with(input, false)
    }

    /// The root pattern `/`.
    pub fn root() -> Self {
        Self {
            segments: Vec::new(),
            normalized: "/".to_owned(),
        }
    }

    fn parse_with(input: &str, allow_wildcard: bool) -> Result<Self, PathError> {
        if input.is_empty() {
            return Err(PathError::Empty);
        }
        if let Some(c) = input.chars().find(|c| matches!(c, '?' | '#')) {
            return Err(PathError::ForbiddenCharacter(c));
        }

        let mut body = input;
        if let Some(rest) = body.strip_prefix('/') {
            body = rest;
        }
        if let Some(rest) = body.strip_suffix('/') {
            body = rest;
        }

        if body.is_empty() {
            // Both "/" and "//" reach here only for the former; duplicate
            // separators are checked below by the split.
            if input == "/" {
                return Ok(Self::root());
            }
            return Err(PathError::DuplicateSeparator);
        }

        let mut segments = Vec::new();
        for part in body.split('/') {
            if part.is_empty() {
                return Err(PathError::DuplicateSeparator);
            }
            segments.push(parse_segment(part)?);
        }

        Self::from_segments(segments, allow_wildcard)
    }

    fn from_segments(segments: Vec<Segment>, allow_wildcard: bool) -> Result<Self, PathError> {
        let last = segments.len().saturating_sub(1);
        let mut seen: Vec<&str> = Vec::new();

        for (index, segment) in segments.iter().enumerate() {
            match segment {
                Segment::Static(_) => {}
                Segment::Capture(name) => {
                    if seen.contains(&name.as_str()) {
                        return Err(PathError::DuplicateCapture(name.clone()));
                    }
                    seen.push(name);
                }
                Segment::Wildcard(name) => {
                    if !allow_wildcard {
                        return Err(PathError::WildcardNotAllowed);
                    }
                    if index != last {
                        return Err(PathError::WildcardNotLast);
                    }
                    if seen.contains(&name.as_str()) {
                        return Err(PathError::DuplicateCapture(name.clone()));
                    }
                    seen.push(name);
                }
            }
        }

        let mut normalized = String::from("/");
        for (index, segment) in segments.iter().enumerate() {
            if index > 0 {
                normalized.push('/');
            }
            segment.write_matchit(&mut normalized);
        }

        Ok(Self {
            segments,
            normalized,
        })
    }

    /// Join a child pattern onto this prefix.
    ///
    /// Leading and trailing slashes of either side are normalized at the join.
    /// Capture names must remain unique across the composed path, and nothing
    /// may follow a catch-all.
    pub fn join(&self, child: &Pattern) -> Result<Pattern, PathError> {
        let mut segments = self.segments.clone();
        segments.extend(child.segments.iter().cloned());
        Self::from_segments(segments, true)
    }

    /// The parsed segments of the pattern.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The normalized matchit pattern text.
    pub fn as_str(&self) -> &str {
        &self.normalized
    }

    /// Iterate over capture names in declaration order, including a wildcard.
    pub fn captures(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().filter_map(Segment::capture_name)
    }

    /// The trailing catch-all name, if this pattern has one.
    pub fn wildcard(&self) -> Option<&str> {
        match self.segments.last() {
            Some(Segment::Wildcard(name)) => Some(name),
            _ => None,
        }
    }

    /// Whether this pattern contains any captures.
    pub fn has_captures(&self) -> bool {
        self.segments
            .iter()
            .any(|segment| segment.capture_name().is_some())
    }

    /// Build a concrete path from this pattern and capture values.
    ///
    /// Every capture declared by the pattern must be supplied exactly once and
    /// no undeclared captures are allowed. A full-segment capture value must be
    /// non-empty and must not contain `/`, `?`, or `#`. A wildcard value must
    /// satisfy [`PathTail::parse`]. Values are inserted verbatim; this method
    /// does not percent-encode them.
    pub fn reverse(&self, captures: &[(&str, &str)]) -> Result<String, ReverseError> {
        let declared: Vec<&str> = self.captures().collect();

        for (name, _) in captures {
            if !declared.contains(name) {
                return Err(ReverseError::UnexpectedCapture((*name).to_owned()));
            }
        }
        for name in &declared {
            if !captures.iter().any(|(provided, _)| provided == name) {
                return Err(ReverseError::MissingCapture((*name).to_owned()));
            }
        }

        let mut path = String::new();
        for segment in &self.segments {
            path.push('/');
            match segment {
                Segment::Static(text) => path.push_str(text),
                Segment::Capture(name) => {
                    let value = lookup_reverse(captures, name);
                    if value.is_empty() || value.contains(['/', '?', '#']) {
                        return Err(ReverseError::InvalidCaptureValue {
                            name: name.clone(),
                            value: value.to_owned(),
                        });
                    }
                    path.push_str(value);
                }
                Segment::Wildcard(name) => {
                    let value = lookup_reverse(captures, name);
                    let tail =
                        PathTail::parse(value).map_err(|_| ReverseError::InvalidCaptureValue {
                            name: name.clone(),
                            value: value.to_owned(),
                        })?;
                    path.push_str(tail.as_str());
                }
            }
        }

        if path.is_empty() {
            path.push('/');
        }
        debug_assert!(path.starts_with('/'));
        Ok(path)
    }
}

fn lookup_reverse<'a>(captures: &'a [(&str, &str)], name: &str) -> &'a str {
    captures
        .iter()
        .find(|(provided, _)| *provided == name)
        .map(|(_, value)| *value)
        .expect("capture presence was validated above")
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.normalized)
    }
}

fn parse_segment(part: &str) -> Result<Segment, PathError> {
    if part.starts_with('{') && part.ends_with('}') && part.len() >= 2 {
        let inner = &part[1..part.len() - 1];
        if inner.contains(['{', '}']) {
            return Err(PathError::UnsupportedSegment(part.to_owned()));
        }
        if let Some(name) = inner.strip_prefix('*') {
            validate_capture_name(name)?;
            return Ok(Segment::Wildcard(name.to_owned()));
        }
        validate_capture_name(inner)?;
        return Ok(Segment::Capture(inner.to_owned()));
    }

    if part.contains(['{', '}', '*']) {
        return Err(PathError::UnsupportedSegment(part.to_owned()));
    }

    Ok(Segment::Static(part.to_owned()))
}

fn validate_capture_name(name: &str) -> Result<(), PathError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(PathError::InvalidCaptureName(name.to_owned()));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(PathError::InvalidCaptureName(name.to_owned()));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(PathError::InvalidCaptureName(name.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_root() {
        let root = Pattern::parse("/").unwrap();
        assert_eq!(root, Pattern::root());
        assert_eq!(root.as_str(), "/");
        assert!(root.segments().is_empty());
        assert!(!root.has_captures());
    }

    #[test]
    fn normalizes_slashes() {
        assert_eq!(Pattern::parse("users").unwrap().as_str(), "/users");
        assert_eq!(Pattern::parse("/users/").unwrap().as_str(), "/users");
        assert_eq!(Pattern::parse("users/").unwrap().as_str(), "/users");
        assert_eq!(
            Pattern::parse("/users/{id}/posts").unwrap().as_str(),
            "/users/{id}/posts"
        );
    }

    #[test]
    fn rejects_duplicate_separators() {
        for input in ["//", "//users", "/users//", "/users//posts", "users//posts"] {
            assert_eq!(
                Pattern::parse(input),
                Err(PathError::DuplicateSeparator),
                "{input:?}"
            );
        }
    }

    #[test]
    fn rejects_empty_and_query_characters() {
        assert_eq!(Pattern::parse(""), Err(PathError::Empty));
        assert_eq!(
            Pattern::parse("/users?id=1"),
            Err(PathError::ForbiddenCharacter('?'))
        );
        assert_eq!(
            Pattern::parse("/users#top"),
            Err(PathError::ForbiddenCharacter('#'))
        );
    }

    #[test]
    fn parses_captures_and_wildcards() {
        let pattern = Pattern::parse("/users/{id}/files/{*rest}").unwrap();
        assert_eq!(
            pattern.segments(),
            [
                Segment::Static("users".into()),
                Segment::Capture("id".into()),
                Segment::Static("files".into()),
                Segment::Wildcard("rest".into()),
            ]
        );
        assert_eq!(pattern.captures().collect::<Vec<_>>(), ["id", "rest"]);
        assert_eq!(pattern.wildcard(), Some("rest"));
    }

    #[test]
    fn rejects_unsupported_matchit_syntax() {
        for input in [
            "/img-{id}.png",
            "/{id}.json",
            "/{{literal}}",
            "/{a}-{b}",
            "/prefix*",
            "/{*rest}/more",
        ] {
            assert!(
                matches!(
                    Pattern::parse(input),
                    Err(PathError::UnsupportedSegment(_)) | Err(PathError::WildcardNotLast)
                ),
                "{input:?} => {:?}",
                Pattern::parse(input)
            );
        }
    }

    #[test]
    fn rejects_bad_capture_names() {
        for input in ["/{}", "/{1id}", "/{user-id}", "/{*}", "/{*rest-more}"] {
            assert!(
                matches!(Pattern::parse(input), Err(PathError::InvalidCaptureName(_))),
                "{input:?} => {:?}",
                Pattern::parse(input)
            );
        }
    }

    #[test]
    fn rejects_duplicate_capture_names() {
        assert_eq!(
            Pattern::parse("/{id}/{id}"),
            Err(PathError::DuplicateCapture("id".into()))
        );
    }

    #[test]
    fn prefixes_reject_wildcards() {
        assert_eq!(
            Pattern::parse_prefix("/files/{*rest}"),
            Err(PathError::WildcardNotAllowed)
        );
        assert!(Pattern::parse_prefix("/users/{id}").is_ok());
    }

    #[test]
    fn joins_patterns() {
        let prefix = Pattern::parse_prefix("/users").unwrap();
        let id = Pattern::parse_prefix("/{id}/").unwrap();
        let page = Pattern::parse("posts").unwrap();
        let full = prefix.join(&id).unwrap().join(&page).unwrap();
        assert_eq!(full.as_str(), "/users/{id}/posts");

        let root = Pattern::root();
        assert_eq!(root.join(&page).unwrap(), page);
    }

    #[test]
    fn reverses_patterns_with_captures_and_wildcards() {
        let root = Pattern::root();
        assert_eq!(root.reverse(&[]).unwrap(), "/");

        let static_path = Pattern::parse("/about").unwrap();
        assert_eq!(static_path.reverse(&[]).unwrap(), "/about");

        let user = Pattern::parse("/users/{id}").unwrap();
        assert_eq!(user.reverse(&[("id", "42")]).unwrap(), "/users/42");

        let files = Pattern::parse("/files/{*rest}").unwrap();
        assert_eq!(
            files.reverse(&[("rest", "docs/a.md")]).unwrap(),
            "/files/docs/a.md"
        );
    }

    #[test]
    fn reverse_rejects_missing_extra_and_invalid_captures() {
        let files = Pattern::parse("/users/{id}/files/{*rest}").unwrap();

        assert_eq!(
            files.reverse(&[("id", "1")]),
            Err(ReverseError::MissingCapture("rest".into()))
        );
        assert_eq!(
            files.reverse(&[("id", "1"), ("rest", "a"), ("extra", "x")]),
            Err(ReverseError::UnexpectedCapture("extra".into()))
        );
        assert_eq!(
            files.reverse(&[("id", "a/b"), ("rest", "a")]),
            Err(ReverseError::InvalidCaptureValue {
                name: "id".into(),
                value: "a/b".into(),
            })
        );
        assert_eq!(
            files.reverse(&[("id", ""), ("rest", "a")]),
            Err(ReverseError::InvalidCaptureValue {
                name: "id".into(),
                value: "".into(),
            })
        );
        assert_eq!(
            files.reverse(&[("id", "1"), ("rest", "")]),
            Err(ReverseError::InvalidCaptureValue {
                name: "rest".into(),
                value: "".into(),
            })
        );
        assert!(matches!(
            files.reverse(&[("id", "1"), ("rest", "/leading")]),
            Err(ReverseError::InvalidCaptureValue { name, .. }) if name == "rest"
        ));
    }

    #[test]
    fn join_rejects_duplicate_captures_and_trailing_content() {
        let a = Pattern::parse_prefix("/{id}").unwrap();
        let b = Pattern::parse("/{id}").unwrap();
        assert_eq!(a.join(&b), Err(PathError::DuplicateCapture("id".into())));

        let mut with_wildcard = Pattern::parse("/files/{*rest}").unwrap();
        let child = Pattern::parse("more").unwrap();
        with_wildcard = Pattern::parse("/files")
            .unwrap()
            .join(&with_wildcard)
            .unwrap();
        assert_eq!(with_wildcard.join(&child), Err(PathError::WildcardNotLast));
    }
}
