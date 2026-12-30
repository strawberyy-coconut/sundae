use crate::{InsertError, MatchError, Pattern, normalize_path, split_target};

/// A captured parameter from a matched path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    /// The capture name declared in the pattern.
    pub name: String,
    /// The raw captured value, normally converted to its typed form by the
    /// generated glue.
    pub value: String,
}

/// A matched route identifier and its raw captured parameters.
#[derive(Debug)]
pub struct RawMatch<'a, Id> {
    id: &'a Id,
    params: Vec<Param>,
}

impl<'a, Id> RawMatch<'a, Id> {
    /// The identifier registered for the matched pattern.
    pub fn id(&self) -> &'a Id {
        self.id
    }

    /// All captured parameters in the order reported by matchit.
    pub fn params(&self) -> &[Param] {
        &self.params
    }

    /// Look up one captured parameter by name.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|param| param.name == name)
            .map(|param| param.value.as_str())
    }

    /// Consume the match and return its captured parameters.
    pub fn into_params(self) -> Vec<Param> {
        self.params
    }
}

/// The closed runtime router used by generated application code.
///
/// A router is built once at application startup and only accepts validated
/// [`Pattern`]s. Lookup targets are split into path, query, and fragment and
/// normalized before matching, so `?query` and `#fragment` never affect route
/// identity.
#[derive(Clone, Debug)]
pub struct Router<Id> {
    inner: matchit::Router<Id>,
}

impl<Id> Default for Router<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id> Router<Id> {
    /// Create an empty router.
    pub fn new() -> Self {
        Self {
            inner: matchit::Router::new(),
        }
    }

    /// Register a validated pattern under `id`.
    pub fn insert(&mut self, pattern: &Pattern, id: Id) -> Result<(), InsertError> {
        self.inner
            .insert(pattern.as_str(), id)
            .map_err(map_insert_error)
    }

    /// Match a lookup target and return the registered id and raw parameters.
    pub fn at(&self, target: &str) -> Result<RawMatch<'_, Id>, MatchError> {
        let target = split_target(target);
        let path = normalize_path(target.path).map_err(MatchError::InvalidPath)?;
        let matched = self.inner.at(&path).map_err(|_| MatchError::NotFound)?;
        let params = matched
            .params
            .iter()
            .map(|(name, value)| Param {
                name: name.to_owned(),
                value: value.to_owned(),
            })
            .collect();

        Ok(RawMatch {
            id: matched.value,
            params,
        })
    }
}

/// Compile-time validation helper used by the route macro.
///
/// Insert every leaf page pattern into a fresh probe during macro expansion.
/// matchit reports shape conflicts exactly as it will at runtime; the macro
/// keeps its own map from normalized pattern text to declaration spans so it
/// can point at both entries.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    inner: matchit::Router<()>,
}

impl Probe {
    /// Create an empty probe.
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a validated pattern, reporting the first conflict or invalid form.
    pub fn insert(&mut self, pattern: &Pattern) -> Result<(), InsertError> {
        self.inner
            .insert(pattern.as_str(), ())
            .map_err(map_insert_error)
    }
}

fn map_insert_error(error: matchit::InsertError) -> InsertError {
    match error {
        matchit::InsertError::Conflict { with } => InsertError::Conflict { with },
        other => InsertError::Invalid {
            reason: other.to_string(),
        },
    }
}
