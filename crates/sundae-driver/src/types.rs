use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::Profile;

/// A bundle request handed to a driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleRequest {
    /// Selected driver name.
    pub driver: String,
    /// Build profile.
    pub profile: Profile,
    /// Application root directory.
    pub app_root: PathBuf,
    /// Bundle output directory owned by the driver.
    pub output_dir: PathBuf,
    /// Package manifest path.
    pub manifest_path: PathBuf,
    /// Explicit compilation target triple requested for Cargo, if any.
    pub compile_target: Option<String>,
    /// Host compilation triple used when no explicit target is requested.
    pub host_triple: String,
}

impl BundleRequest {
    /// Create a request with the detected host triple default.
    pub fn new(
        driver: impl Into<String>,
        app_root: impl Into<PathBuf>,
        output_dir: impl Into<PathBuf>,
        manifest_path: impl Into<PathBuf>,
        profile: Profile,
    ) -> Self {
        Self {
            driver: driver.into(),
            profile,
            app_root: app_root.into(),
            output_dir: output_dir.into(),
            manifest_path: manifest_path.into(),
            compile_target: None,
            host_triple: default_host_triple(),
        }
    }

    /// Set the explicit Cargo compilation target triple.
    pub fn with_compile_target(mut self, triple: impl Into<String>) -> Self {
        self.compile_target = Some(triple.into());
        self
    }

    /// Override the host compilation triple used for validation.
    pub fn with_host_triple(mut self, triple: impl Into<String>) -> Self {
        self.host_triple = triple.into();
        self
    }
}

/// Rough host triple derived from Rust's compile-time architecture and OS.
pub fn default_host_triple() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "linux" => format!("{arch}-unknown-linux-gnu"),
        "macos" => format!("{arch}-apple-darwin"),
        "windows" => format!("{arch}-pc-windows-msvc"),
        other => format!("{arch}-unknown-{other}"),
    }
}

/// A compile target required by a driver implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileTargetRequirement {
    /// The driver compiles for the host.
    Host,
    /// The driver requires one exact triple, such as `wasm32-unknown-unknown`.
    Exact(&'static str),
}

/// The result of a successful driver bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleArtifacts {
    /// Driver name.
    pub driver: String,
    /// Build profile.
    pub profile: Profile,
    /// Output folder containing the bundled artifacts.
    pub output_dir: PathBuf,
    /// Files produced inside `output_dir`.
    pub outputs: Vec<PathBuf>,
    /// Free-form build metadata for reports.
    pub metadata: BTreeMap<String, String>,
}

impl BundleArtifacts {
    /// Create an artifact report for `driver` and `profile`.
    pub fn new(
        driver: impl Into<String>,
        profile: Profile,
        output_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            driver: driver.into(),
            profile,
            output_dir: output_dir.into(),
            outputs: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    /// Add one produced output file.
    pub fn with_output(mut self, path: impl Into<PathBuf>) -> Self {
        self.outputs.push(path.into());
        self
    }

    /// Add build metadata.
    pub fn with_metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }
}
