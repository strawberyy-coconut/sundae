use std::fmt;
use std::str::FromStr;

use crate::PathTailError;

/// The validated remainder matched by a trailing `{*rest}` catch-all.
///
/// The tail is exposed as non-empty segments rather than a raw string slice.
/// A tail never has a leading or trailing `/`, never contains empty segments,
/// and never contains a query `?` or fragment `#`; those are split off the
/// lookup target before matching.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PathTail {
    raw: String,
    segments: Vec<String>,
}

impl PathTail {
    /// Validate a raw catch-all value captured by the router.
    pub fn parse(raw: &str) -> Result<Self, PathTailError> {
        if raw.is_empty() {
            return Err(PathTailError::Empty);
        }
        if let Some(c) = raw.chars().find(|c| matches!(c, '?' | '#')) {
            return Err(PathTailError::ForbiddenCharacter(c));
        }
        if raw.starts_with('/') || raw.ends_with('/') || raw.contains("//") {
            return Err(PathTailError::EmptySegment);
        }

        let segments: Vec<String> = raw.split('/').map(str::to_owned).collect();
        if segments.iter().any(String::is_empty) {
            return Err(PathTailError::EmptySegment);
        }

        Ok(Self {
            raw: segments.join("/"),
            segments,
        })
    }

    /// The segments of the tail, in order.
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Iterate over the segments of the tail.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().map(String::as_str)
    }

    /// The normalized `/`-joined tail.
    pub fn as_str(&self) -> &str {
        &self.raw
    }
}

impl fmt::Display for PathTail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

impl FromStr for PathTail {
    type Err = PathTailError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_segments() {
        let tail = PathTail::parse("docs/getting-started/install").unwrap();
        assert_eq!(tail.segments(), ["docs", "getting-started", "install"]);
        assert_eq!(
            tail.iter().collect::<Vec<_>>(),
            ["docs", "getting-started", "install"]
        );
        assert_eq!(tail.as_str(), "docs/getting-started/install");
        assert_eq!(tail.to_string(), "docs/getting-started/install");
    }

    #[test]
    fn rejects_empty_and_malformed_tails() {
        assert_eq!(PathTail::parse(""), Err(PathTailError::Empty));
        assert_eq!(PathTail::parse("/a"), Err(PathTailError::EmptySegment));
        assert_eq!(PathTail::parse("a/"), Err(PathTailError::EmptySegment));
        assert_eq!(PathTail::parse("a//b"), Err(PathTailError::EmptySegment));
        assert_eq!(
            PathTail::parse("a?b"),
            Err(PathTailError::ForbiddenCharacter('?'))
        );
        assert_eq!(
            PathTail::parse("a#b"),
            Err(PathTailError::ForbiddenCharacter('#'))
        );
    }

    #[test]
    fn from_str_matches_parse() {
        let parsed: PathTail = "a/b".parse().unwrap();
        assert_eq!(parsed, PathTail::parse("a/b").unwrap());
    }
}
