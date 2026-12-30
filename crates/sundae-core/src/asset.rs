use std::fmt;

/// Intrinsic pixel dimensions parsed from an image header at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dimensions {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// How a target delivers an asset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetStrategy {
    /// Embed the bytes in the artifact.
    Embed,
    /// Copy the file under a content-addressed name and serve it from a base URL.
    HashedUrl {
        /// Public base URL or path prefix for emitted asset files.
        base: String,
    },
    /// Inline the asset into a generated text artifact.
    Inline,
}

/// A logical asset descriptor emitted by `asset!`.
///
/// Application code names the asset once; targets decide whether to embed the
/// bytes or serve them from a hashed URL. The descriptor carries the logical
/// source path, media type, content hash, optional intrinsic dimensions, and
/// the compiled bytes so every strategy agrees on the same identity.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    source: &'static str,
    media_type: &'static str,
    hash: &'static str,
    dimensions: Option<Dimensions>,
    bytes: &'static [u8],
}

impl Asset {
    /// Construct an asset descriptor. Called by generated `asset!` code.
    pub const fn new(
        source: &'static str,
        media_type: &'static str,
        hash: &'static str,
        dimensions: Option<Dimensions>,
        bytes: &'static [u8],
    ) -> Self {
        Self {
            source,
            media_type,
            hash,
            dimensions,
            bytes,
        }
    }

    /// The normalized root-relative logical path, such as `/assets/logo.png`.
    pub const fn source(&self) -> &'static str {
        self.source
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

    /// The compiled asset bytes.
    pub const fn bytes(&self) -> &'static [u8] {
        self.bytes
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
            .field("media_type", &self.media_type)
            .field("hash", &self.hash)
            .field("dimensions", &self.dimensions)
            .field("bytes_len", &self.bytes.len())
            .finish()
    }
}
