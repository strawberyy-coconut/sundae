use std::fmt;

/// An error in a route pattern or a lookup path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathError {
    /// The path was empty.
    Empty,
    /// The path contained an empty segment, such as `//`.
    DuplicateSeparator,
    /// A lookup path did not start with `/`.
    MissingLeadingSlash,
    /// A path contained a character reserved for query strings or fragments.
    ForbiddenCharacter(char),
    /// A segment used matchit syntax outside Sundae's restricted grammar.
    UnsupportedSegment(String),
    /// A capture name was empty or was not an ASCII identifier.
    InvalidCaptureName(String),
    /// A named capture appeared twice in one composed path.
    DuplicateCapture(String),
    /// A catch-all appeared before the final segment or was joined after.
    WildcardNotLast,
    /// A catch-all appeared on a scope prefix, where it is not allowed.
    WildcardNotAllowed,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "path must not be empty"),
            Self::DuplicateSeparator => {
                write!(f, "path must not contain empty segments or duplicate `/`")
            }
            Self::MissingLeadingSlash => write!(f, "a lookup path must start with `/`"),
            Self::ForbiddenCharacter(c) => {
                write!(
                    f,
                    "path must not contain `{c}`; query and fragment are separate"
                )
            }
            Self::UnsupportedSegment(segment) => write!(
                f,
                "unsupported path segment `{segment}`; use static text, `{{name}}`, or a trailing `{{*rest}}`"
            ),
            Self::InvalidCaptureName(name) => write!(
                f,
                "invalid capture name `{name}`; names must be ASCII identifiers"
            ),
            Self::DuplicateCapture(name) => {
                write!(
                    f,
                    "capture `{name}` is declared more than once in this path"
                )
            }
            Self::WildcardNotLast => {
                write!(f, "a catch-all must be the final segment of a page path")
            }
            Self::WildcardNotAllowed => {
                write!(f, "a catch-all is not allowed on a scope prefix")
            }
        }
    }
}

impl std::error::Error for PathError {}

/// An error validating a matched wildcard tail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathTailError {
    /// The tail was empty.
    Empty,
    /// The tail contained an empty segment, a leading slash, or a trailing slash.
    EmptySegment,
    /// The tail contained a character reserved for query strings or fragments.
    ForbiddenCharacter(char),
}

impl fmt::Display for PathTailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "a wildcard tail must not be empty"),
            Self::EmptySegment => write!(
                f,
                "a wildcard tail must be `/`-separated non-empty segments without leading or trailing `/`"
            ),
            Self::ForbiddenCharacter(c) => {
                write!(f, "a wildcard tail must not contain `{c}`")
            }
        }
    }
}

impl std::error::Error for PathTailError {}

/// An error constructing a path from a pattern and capture values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReverseError {
    /// A capture declared by the pattern was not supplied.
    MissingCapture(String),
    /// A supplied capture is not declared by the pattern.
    UnexpectedCapture(String),
    /// A capture value cannot be placed in a path as given.
    InvalidCaptureValue {
        /// The capture name.
        name: String,
        /// The offending value.
        value: String,
    },
}

impl fmt::Display for ReverseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCapture(name) => write!(f, "missing value for capture `{name}`"),
            Self::UnexpectedCapture(name) => {
                write!(f, "capture `{name}` is not declared by this pattern")
            }
            Self::InvalidCaptureValue { name, value } => {
                write!(f, "value `{value}` is not valid for capture `{name}`")
            }
        }
    }
}

impl std::error::Error for ReverseError {}

/// An error inserting a pattern into a router or a compile-time probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertError {
    /// The pattern conflicts with a route that was already registered.
    Conflict {
        /// The previously registered pattern, as reported by matchit.
        with: String,
    },
    /// matchit rejected a pattern that passed Sundae's parser.
    Invalid {
        /// The underlying matchit diagnostic.
        reason: String,
    },
}

impl fmt::Display for InsertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { with } => {
                write!(f, "route conflicts with `{with}`")
            }
            Self::Invalid { reason } => write!(f, "invalid route pattern: {reason}"),
        }
    }
}

impl std::error::Error for InsertError {}

/// An error matching a lookup target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchError {
    /// The target's path portion was not a valid normalized path.
    InvalidPath(PathError),
    /// No route matched the target.
    NotFound,
}

impl fmt::Display for MatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath(error) => write!(f, "invalid lookup path: {error}"),
            Self::NotFound => write!(f, "no route matched the path"),
        }
    }
}

impl std::error::Error for MatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPath(error) => Some(error),
            Self::NotFound => None,
        }
    }
}
