use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_core::Asset;

pub use sundae_build::{AssetManifest, AssetManifestEntry, hash_hex};

use crate::TargetError;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Hashes, copies, and records assets emitted into a target output directory.
#[derive(Clone, Debug)]
pub struct AssetPipeline {
    output_dir: PathBuf,
    manifest: AssetManifest,
}

impl AssetPipeline {
    /// Create a pipeline writing into `output_dir`.
    pub fn new(output_dir: impl Into<PathBuf>) -> Self {
        Self {
            output_dir: output_dir.into(),
            manifest: AssetManifest::new(),
        }
    }

    /// The target output directory.
    pub fn output_dir(&self) -> &Path {
        &self.output_dir
    }

    /// The manifest collected so far.
    pub fn manifest(&self) -> &AssetManifest {
        &self.manifest
    }

    /// Consume the pipeline and return the manifest.
    pub fn into_manifest(self) -> AssetManifest {
        self.manifest
    }

    /// Emit a logical [`Asset`] under its content-addressed file name.
    pub fn emit(&mut self, asset: Asset) -> Result<AssetManifestEntry, TargetError> {
        let emitted = asset.hashed_file_name();
        write_atomic(&self.output_dir, &emitted, asset.bytes())?;
        let entry = AssetManifestEntry {
            logical: asset.source().to_owned(),
            hash: asset.hash().to_owned(),
            media_type: asset.media_type().to_owned(),
            emitted,
        };
        self.record(entry.clone());
        Ok(entry)
    }

    /// Hash raw bytes, emit them under a content-addressed name, and record them.
    pub fn emit_bytes(
        &mut self,
        logical: &str,
        media_type: &str,
        bytes: &[u8],
    ) -> Result<AssetManifestEntry, TargetError> {
        let hash = hash_hex(bytes);
        let emitted = sundae_build::hashed_asset_name(logical, &hash).ok_or_else(|| {
            TargetError::new(format!("asset logical path `{logical}` has no file name"))
        })?;
        write_atomic(&self.output_dir, &emitted, bytes)?;
        let entry = AssetManifestEntry {
            logical: logical.to_owned(),
            hash,
            media_type: media_type.to_owned(),
            emitted,
        };
        self.record(entry.clone());
        Ok(entry)
    }

    /// Write the collected manifest to `path`.
    pub fn write_manifest(&self, path: &Path) -> Result<(), TargetError> {
        self.manifest
            .write_to(path)
            .map_err(|error| TargetError::new(error.to_string()))
    }

    fn record(&mut self, entry: AssetManifestEntry) {
        if let Some(existing) = self
            .manifest
            .entries
            .iter_mut()
            .find(|existing| existing.logical == entry.logical)
        {
            *existing = entry;
        } else {
            self.manifest.entries.push(entry);
        }
    }
}

fn write_atomic(directory: &Path, file_name: &str, bytes: &[u8]) -> Result<(), TargetError> {
    fs::create_dir_all(directory).map_err(|error| {
        TargetError::new(format!(
            "could not create output directory `{}`: {error}",
            directory.display()
        ))
    })?;
    let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let temporary = directory.join(format!(".{file_name}.tmp-{}-{id}", std::process::id()));
    fs::write(&temporary, bytes).map_err(|error| {
        TargetError::new(format!(
            "could not write temporary output `{}`: {error}",
            temporary.display()
        ))
    })?;
    let target = directory.join(file_name);
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        return Err(TargetError::new(format!(
            "could not finalize output `{}`: {error}",
            target.display()
        )));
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
                "sundae-target-assets-{}-{}",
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
    fn emits_content_addressed_assets_and_manifest() {
        let dir = TempDir::new();
        let mut pipeline = AssetPipeline::new(&dir.0);
        let asset = Asset::new(
            "/assets/logo.txt",
            "text/plain",
            "0123456789abcdef",
            None,
            b"logo-bytes",
        );
        let entry = pipeline.emit(asset).unwrap();
        assert_eq!(entry.emitted, "logo.0123456789abcdef.txt");
        assert_eq!(fs::read(dir.0.join(&entry.emitted)).unwrap(), b"logo-bytes");
        assert_eq!(pipeline.manifest().entries().len(), 1);

        let raw = pipeline
            .emit_bytes("/generated/extra.bin", "application/octet-stream", b"raw")
            .unwrap();
        assert!(raw.emitted.starts_with("extra."));
        assert_eq!(fs::read(dir.0.join(&raw.emitted)).unwrap(), b"raw");

        let manifest_path = dir.0.join("assets.json");
        pipeline.write_manifest(&manifest_path).unwrap();
        let loaded: AssetManifest =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        assert_eq!(loaded, *pipeline.manifest());
        assert_eq!(loaded.find("/assets/logo.txt").unwrap(), &entry);
    }

    #[test]
    fn re_emitting_same_logical_asset_replaces_entry() {
        let dir = TempDir::new();
        let mut pipeline = AssetPipeline::new(&dir.0);
        pipeline
            .emit_bytes("/a/file.bin", "application/octet-stream", b"one")
            .unwrap();
        let second = pipeline
            .emit_bytes("/a/file.bin", "application/octet-stream", b"two")
            .unwrap();
        assert_eq!(pipeline.manifest().entries().len(), 1);
        assert_eq!(pipeline.manifest().entries()[0], second);
    }
}
