use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::config::Config;
use crate::run::BuildError;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// One asset mapping from logical path and content hash to an emitted file name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetManifestEntry {
    /// Root-relative logical source path.
    pub logical: String,
    /// Lowercase hexadecimal SHA-256 content hash.
    pub hash: String,
    /// Media type derived from the file extension.
    pub media_type: String,
    /// Content-addressed output file name relative to the output directory.
    pub emitted: String,
}

/// Content-addressed asset manifest shared by the build pipeline and targets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetManifest {
    /// Entries sorted by logical path.
    pub entries: Vec<AssetManifestEntry>,
}

impl AssetManifest {
    /// Create an empty manifest.
    pub fn new() -> Self {
        Self::default()
    }

    /// All entries in logical-path order.
    pub fn entries(&self) -> &[AssetManifestEntry] {
        &self.entries
    }

    /// Find the entry for a logical path.
    pub fn find(&self, logical: &str) -> Option<&AssetManifestEntry> {
        self.entries.iter().find(|entry| entry.logical == logical)
    }

    /// Write the manifest as pretty JSON atomically.
    pub fn write_to(&self, path: &Path) -> Result<(), BuildError> {
        let json = serde_json::to_vec_pretty(self).map_err(|error| BuildError::Io {
            operation: "encode asset manifest".to_owned(),
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("assets-manifest.json");
        write_atomic(parent, file_name, &json)
    }
}

/// The result of the pre-compile asset manifest stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetManifestBuild {
    /// The generated manifest.
    pub manifest: AssetManifest,
    /// Path of the written manifest JSON.
    pub manifest_path: PathBuf,
    /// Declared source files that Cargo should watch.
    pub source_files: Vec<PathBuf>,
}

/// Compute the lowercase hexadecimal SHA-256 of `bytes`.
pub fn hash_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// The media type associated with a logical asset path.
pub fn media_type_for(logical: &str) -> &'static str {
    let extension = logical
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("json") => "application/json",
        Some("txt") => "text/plain",
        Some("html") => "text/html",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// Compute the content-addressed emitted file name for a logical path and hash.
pub fn hashed_asset_name(logical: &str, hash: &str) -> Option<String> {
    let file_name = logical.rsplit('/').next().filter(|name| !name.is_empty())?;
    match file_name.rsplit_once('.') {
        Some((stem, extension)) => Some(format!("{stem}.{hash}.{extension}")),
        None => Some(format!("{file_name}.{hash}")),
    }
}

/// Collect logical asset paths from the configured `[app] assets` root.
pub fn collect_configured_assets(
    app_root: &Path,
    config: &Config,
) -> Result<Vec<String>, BuildError> {
    let Some(assets) = &config.app.assets else {
        return Ok(Vec::new());
    };
    let normalized = crate::config::normalize_declared_path(assets, false).map_err(|message| {
        BuildError::Config(crate::config::ConfigError::Invalid(format!(
            "[app] assets `{assets}` is invalid: {message}"
        )))
    })?;
    let assets_root = app_root.join(&normalized);
    if !assets_root.is_dir() {
        return Err(BuildError::Config(crate::config::ConfigError::Invalid(
            format!(
                "[app] assets path `{assets}` is not a directory at `{}`",
                assets_root.display()
            ),
        )));
    }

    let mut logical = Vec::new();
    for entry in WalkDir::new(&assets_root) {
        let entry = entry.map_err(|error| BuildError::Io {
            operation: "walk configured assets directory".to_owned(),
            path: assets_root.clone(),
            message: error.to_string(),
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(app_root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        logical.push(format!("/{}", relative.trim_start_matches('/')));
    }
    logical.sort();
    logical.dedup();
    Ok(logical)
}

/// Build and write the asset manifest for explicit logical declarations.
pub fn build_asset_manifest(
    app_root: &Path,
    logical_paths: &[String],
    manifest_path: &Path,
) -> Result<AssetManifestBuild, BuildError> {
    let mut logical = BTreeSet::new();
    for path in logical_paths {
        let normalized = normalize_logical_asset(path).map_err(|message| {
            BuildError::Config(crate::config::ConfigError::Invalid(format!(
                "asset declaration `{path}` is invalid: {message}"
            )))
        })?;
        logical.insert(normalized);
    }

    let mut entries = Vec::with_capacity(logical.len());
    let mut source_files = Vec::with_capacity(logical.len());
    for logical in logical {
        let relative = logical.trim_start_matches('/');
        let source = app_root.join(relative);
        let bytes = fs::read(&source).map_err(|error| BuildError::Io {
            operation: format!("read declared asset `{logical}`"),
            path: source.clone(),
            message: error.to_string(),
        })?;
        let hash = hash_hex(&bytes);
        let emitted = hashed_asset_name(&logical, &hash).ok_or_else(|| {
            BuildError::Config(crate::config::ConfigError::Invalid(format!(
                "asset declaration `{logical}` has no file name"
            )))
        })?;
        let media_type = media_type_for(relative).to_owned();
        entries.push(AssetManifestEntry {
            logical,
            hash,
            media_type,
            emitted,
        });
        source_files.push(source);
    }

    let manifest = AssetManifest { entries };
    manifest.write_to(manifest_path)?;
    source_files.sort();
    source_files.dedup();
    Ok(AssetManifestBuild {
        manifest,
        manifest_path: manifest_path.to_path_buf(),
        source_files,
    })
}

/// Build the asset manifest from the `[app] assets` directory, if configured.
///
/// When no assets directory is configured, any previous manifest is removed so
/// `asset!` falls back to direct compile-time hashing.
pub fn build_configured_asset_manifest(
    app_root: &Path,
    config: &Config,
    manifest_path: &Path,
) -> Result<Option<AssetManifestBuild>, BuildError> {
    if config.app.assets.is_none() {
        match fs::remove_file(manifest_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(BuildError::Io {
                    operation: "remove stale asset manifest".to_owned(),
                    path: manifest_path.to_path_buf(),
                    message: error.to_string(),
                });
            }
        }
        return Ok(None);
    }

    let logical = collect_configured_assets(app_root, config)?;
    build_asset_manifest(app_root, &logical, manifest_path).map(Some)
}

/// Copy every manifest asset into `output_dir`, verifying content hashes.
///
/// A source whose hash no longer matches the manifest fails before its output
/// is replaced, so a stale manifest never produces a mismatched artifact.
pub fn copy_manifest_assets(
    app_root: &Path,
    manifest: &AssetManifest,
    output_dir: &Path,
) -> Result<Vec<PathBuf>, BuildError> {
    let mut outputs = Vec::with_capacity(manifest.entries.len());
    for entry in &manifest.entries {
        let source = app_root.join(entry.logical.trim_start_matches('/'));
        let bytes = fs::read(&source).map_err(|error| BuildError::Io {
            operation: format!("read asset `{}`", entry.logical),
            path: source.clone(),
            message: error.to_string(),
        })?;
        let actual = hash_hex(&bytes);
        if actual != entry.hash {
            return Err(BuildError::Io {
                operation: format!("verify asset `{}`", entry.logical),
                path: source,
                message: format!(
                    "content hash mismatch: manifest expects {}, file has {}",
                    entry.hash, actual
                ),
            });
        }
        write_atomic(output_dir, &entry.emitted, &bytes)?;
        outputs.push(output_dir.join(&entry.emitted));
    }
    Ok(outputs)
}

fn normalize_logical_asset(raw: &str) -> Result<String, String> {
    if !raw.starts_with('/') {
        return Err("path must be root-relative and start with `/`".to_owned());
    }
    let replaced = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("path must not contain `..` segments".to_owned());
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("path must name a file".to_owned());
    }
    Ok(format!("/{}", parts.join("/")))
}

fn write_atomic(directory: &Path, file_name: &str, bytes: &[u8]) -> Result<(), BuildError> {
    fs::create_dir_all(directory).map_err(|error| BuildError::Io {
        operation: "create asset output directory".to_owned(),
        path: directory.to_path_buf(),
        message: error.to_string(),
    })?;
    let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let temporary = directory.join(format!(".{file_name}.tmp-{}-{id}", std::process::id()));
    fs::write(&temporary, bytes).map_err(|error| BuildError::Io {
        operation: "write temporary asset file".to_owned(),
        path: temporary.clone(),
        message: error.to_string(),
    })?;
    let target = directory.join(file_name);
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        return Err(BuildError::Io {
            operation: "finalize asset file".to_owned(),
            path: target,
            message: error.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "sundae-build-assets-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn builds_manifest_and_copies_verified_assets() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets")).unwrap();
        fs::write(dir.0.join("assets/logo.txt"), "logo").unwrap();
        let manifest_path = dir.0.join("state/assets-manifest.json");
        let build =
            build_asset_manifest(&dir.0, &["/assets/logo.txt".to_owned()], &manifest_path).unwrap();
        assert_eq!(build.manifest.entries().len(), 1);
        let entry = &build.manifest.entries()[0];
        assert_eq!(entry.logical, "/assets/logo.txt");
        assert_eq!(entry.hash, hash_hex(b"logo"));
        assert_eq!(entry.media_type, "text/plain");
        assert_eq!(entry.emitted, format!("logo.{}.txt", hash_hex(b"logo")));
        assert_eq!(build.source_files, [dir.0.join("assets/logo.txt")]);

        let written: AssetManifest =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        assert_eq!(written, build.manifest);

        let outputs = copy_manifest_assets(&dir.0, &build.manifest, &dir.0.join("dist")).unwrap();
        assert_eq!(outputs, [dir.0.join("dist").join(&entry.emitted)]);
        assert_eq!(fs::read(&outputs[0]).unwrap(), b"logo");
    }

    #[test]
    fn copy_rejects_stale_source_content() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets")).unwrap();
        fs::write(dir.0.join("assets/logo.txt"), "old").unwrap();
        let build = build_asset_manifest(
            &dir.0,
            &["/assets/logo.txt".to_owned()],
            &dir.0.join("manifest.json"),
        )
        .unwrap();
        fs::write(dir.0.join("assets/logo.txt"), "new").unwrap();
        let error = copy_manifest_assets(&dir.0, &build.manifest, &dir.0.join("dist")).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("verify asset `/assets/logo.txt`"), "{text}");
        assert!(text.contains("content hash mismatch"), "{text}");
        assert!(!dir.0.join("dist").exists());
    }

    #[test]
    fn configured_assets_directory_is_scanned_recursively() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets/nested")).unwrap();
        fs::write(dir.0.join("assets/a.txt"), "a").unwrap();
        fs::write(dir.0.join("assets/nested/b.txt"), "b").unwrap();
        let config = Config::parse("[app]\nassets = \"assets\"\n").unwrap();
        let build = build_configured_asset_manifest(
            &dir.0,
            &config,
            &dir.0.join("state/assets-manifest.json"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            build
                .manifest
                .entries()
                .iter()
                .map(|entry| entry.logical.as_str())
                .collect::<Vec<_>>(),
            ["/assets/a.txt", "/assets/nested/b.txt"]
        );
    }
}
