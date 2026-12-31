use sundae_core::{Asset, AssetSource, AssetStrategy};

/// Web asset strategy: resolve logical assets to URLs under the serving root.
///
/// `base` is a path prefix such as `""` (default, `/assets/logo.png`) or
/// `/app` (`/app/assets/logo.png`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    base: String,
}

impl Url {
    /// Create a URL strategy with a path prefix.
    pub fn new(base: impl Into<String>) -> Self {
        Self { base: base.into() }
    }

    /// The configured path prefix.
    pub fn base(&self) -> &str {
        &self.base
    }
}

impl Default for Url {
    fn default() -> Self {
        Self::new("")
    }
}

impl AssetStrategy for Url {
    fn resolve(&self, asset: &Asset) -> AssetSource {
        AssetSource::Url(format!(
            "{}{}",
            self.base.trim_end_matches('/'),
            asset.source()
        ))
    }
}
