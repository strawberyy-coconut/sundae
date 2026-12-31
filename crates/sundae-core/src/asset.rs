use std::fmt;
use std::path::PathBuf;

/// Intrinsic pixel dimensions parsed from an image header at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dimensions {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// A logical asset declaration emitted by `asset!`.
///
/// The descriptor carries no compiled bytes: the asset stays a file on disk.
/// Native targets resolve it relative to the working directory; web targets
/// resolve it to a URL under the serving root. The target host installs the
/// concrete [`AssetStrategy`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    source: &'static str,
    origin: &'static str,
    media_type: &'static str,
    hash: &'static str,
    dimensions: Option<Dimensions>,
}

impl Asset {
    /// Construct an asset descriptor. Called by generated `asset!` code.
    pub const fn new(
        source: &'static str,
        origin: &'static str,
        media_type: &'static str,
        hash: &'static str,
        dimensions: Option<Dimensions>,
    ) -> Self {
        Self {
            source,
            origin,
            media_type,
            hash,
            dimensions,
        }
    }

    /// The normalized root-relative logical path, such as `/assets/logo.png`.
    pub const fn source(&self) -> &'static str {
        self.source
    }

    /// The absolute source path captured at compile time.
    pub const fn origin(&self) -> &'static str {
        self.origin
    }

    /// The media type derived from the asset file.
    pub const fn media_type(&self) -> &'static str {
        self.media_type
    }

    /// The lowercase hexadecimal SHA-256 content hash.
    pub const fn hash(&self) -> &'static str {
        self.hash
    }

    /// Intrinsic image dimensions when the header could be parsed.
    pub const fn dimensions(&self) -> Option<Dimensions> {
        self.dimensions
    }

    /// The file name stem before the extension.
    pub fn file_stem(&self) -> &str {
        let name = self.source.rsplit('/').next().unwrap_or(self.source);
        name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name)
    }

    /// The file extension without the leading dot, if any.
    pub fn extension(&self) -> Option<&str> {
        let name = self.source.rsplit('/').next().unwrap_or(self.source);
        name.rsplit_once('.').map(|(_, extension)| extension)
    }

    /// The content-addressed file name, such as `logo.3f...a1.png`.
    pub fn hashed_file_name(&self) -> String {
        match self.extension() {
            Some(extension) => format!("{}.{}.{}", self.file_stem(), self.hash, extension),
            None => format!("{}.{}", self.file_stem(), self.hash),
        }
    }
}

impl fmt::Debug for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Asset")
            .field("source", &self.source)
            .field("origin", &self.origin)
            .field("media_type", &self.media_type)
            .field("hash", &self.hash)
            .field("dimensions", &self.dimensions)
            .finish()
    }
}

/// How a host resolves an [`Asset`] for the current target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetSource {
    /// A file path (native targets): relative to the working directory, or a
    /// bundled file inside an output folder.
    Path(PathBuf),
    /// A URL (web targets): relative to the serving root.
    Url(String),
}

/// Resolves logical assets into the delivery form used by the target host.
pub trait AssetStrategy: 'static {
    /// Resolve `asset` into its target-appropriate source.
    fn resolve(&self, asset: &Asset) -> AssetSource;
}

/// Default strategy: look for the logical source path relative to the current
/// working directory (for example `assets/logo.png`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Cwd;

impl AssetStrategy for Cwd {
    fn resolve(&self, asset: &Asset) -> AssetSource {
        AssetSource::Path(PathBuf::from(asset.source().trim_start_matches('/')))
    }
}

/// A context that exposes the host-installed asset strategy.
pub trait HasAssets {
    /// Borrow the active asset strategy.
    fn asset_strategy(&self) -> &dyn AssetStrategy;
}
