//! App-owned sidecar asset loading.
//!
//! Sundae and the native driver have no asset abstraction (D70): the
//! application decides where its files live and how they are found. This
//! module is the whole convention for Field Notes:
//!
//! 1. `FIELD_NOTES_ASSETS` names an explicit asset directory when set;
//! 2. `<executable dir>/assets/welcome.txt` is used for a copied `dist/` folder;
//! 3. `<crate manifest>/assets/welcome.txt` is the development fallback used by
//!    `cargo run`, where the executable lives under `target/`.
//!
//! The file is read at runtime; nothing embeds it into the binary.

use std::path::{Path, PathBuf};

/// The asset file name looked up by [`load_welcome`].
pub const WELCOME_FILE: &str = "welcome.txt";

/// Candidate asset directories in lookup order.
pub fn asset_dirs() -> Vec<PathBuf> {
    // The environment override is authoritative: when set, only that
    // directory is searched so tests and deployments can prove a missing file
    // fails instead of silently falling back to the source tree.
    if let Some(dir) = std::env::var_os("FIELD_NOTES_ASSETS") {
        return vec![PathBuf::from(dir)];
    }
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("assets"));
    }
    // Development fallback only: release builds never read the build
    // machine's source tree.
    #[cfg(debug_assertions)]
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
    dirs
}

/// Load the sidecar welcome text, returning the file path that was read.
pub fn load_welcome() -> Result<(PathBuf, String), String> {
    let candidates = asset_dirs();
    for dir in &candidates {
        let path = dir.join(WELCOME_FILE);
        if path.is_file() {
            return match std::fs::read_to_string(&path) {
                Ok(text) => Ok((path, text)),
                Err(error) => Err(format!("failed to read {}: {error}", path.display())),
            };
        }
    }
    let searched = candidates
        .iter()
        .map(|dir| dir.join(WELCOME_FILE).display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "welcome asset not found; copy app/assets/welcome.txt next to the executable (searched: {searched})"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_fallback_finds_the_sidecar_asset() {
        let (path, text) =
            load_welcome().expect("app/assets/welcome.txt should exist in the crate");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(WELCOME_FILE)
        );
        assert!(text.contains("Field Notes"));
    }
}
