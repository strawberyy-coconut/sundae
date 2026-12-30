use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use crate::Profile;
use crate::assets::AssetManifest;

/// A resolved build request handed to a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildRequest {
    /// Selected target name.
    pub target: String,
    /// Build profile.
    pub profile: Profile,
    /// Application root directory.
    pub app_root: PathBuf,
    /// Target output/artifact directory.
    pub output_dir: PathBuf,
    /// Package manifest path.
    pub manifest_path: PathBuf,
    /// Explicit compilation target triple requested for Cargo, if any.
    pub compile_target: Option<String>,
    /// Host compilation triple used when no explicit target is requested.
    pub host_triple: String,
}

impl BuildRequest {
    /// Create a request for `target` with the detected host triple default.
    pub fn new(
        target: impl Into<String>,
        app_root: impl Into<PathBuf>,
        output_dir: impl Into<PathBuf>,
        manifest_path: impl Into<PathBuf>,
        profile: Profile,
    ) -> Self {
        Self {
            target: target.into(),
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

/// A compile target required by a target implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileTargetRequirement {
    /// The target compiles for the host.
    Host,
    /// The target requires one exact triple, such as `wasm32-unknown-unknown`.
    Exact(&'static str),
}

/// A coarse capability advertised by a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Clipboard read/write support.
    Clipboard,
    /// Native or browser file dialogs.
    FileDialog,
    /// Drag-and-drop file input.
    FileDrop,
    /// Assets can be embedded in the artifact.
    EmbeddedAssets,
    /// Assets can be served from hashed URLs.
    HashedUrlAssets,
    /// Assets can be inlined into generated text artifacts.
    InlineAssets,
    /// Async or synchronous storage access.
    Storage,
    /// HTTP client capability.
    Http,
}

/// A runnable local command produced by a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunCommand {
    /// Executable path or program name.
    pub program: PathBuf,
    /// Program arguments.
    pub args: Vec<String>,
    /// Optional working directory.
    pub working_dir: Option<PathBuf>,
    /// Extra environment variables.
    pub env: BTreeMap<String, String>,
}

impl RunCommand {
    /// Create a runnable command.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            working_dir: None,
            env: BTreeMap::new(),
        }
    }

    /// Append one argument.
    pub fn arg(mut self, argument: impl Into<String>) -> Self {
        self.args.push(argument.into());
        self
    }

    /// Append several arguments.
    pub fn args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Set the working directory.
    pub fn working_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_dir = Some(directory.into());
        self
    }

    /// Set an environment variable.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Build a [`Command`] for this runnable.
    pub fn to_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(directory) = &self.working_dir {
            command.current_dir(directory);
        }
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }
}

/// Metadata describing what a target produced.
///
/// A target returns artifacts only after successful assembly so the CLI never
/// presents a half-updated output directory as current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifacts {
    /// Target name.
    pub target: String,
    /// Build profile.
    pub profile: Profile,
    /// A local runnable command, when the target produces one.
    pub runnable: Option<RunCommand>,
    /// A served output directory, when the target produces one.
    pub served_directory: Option<PathBuf>,
    /// Emitted asset manifest, when assets were assembled.
    pub assets: Option<AssetManifest>,
    /// Emitted output paths.
    pub outputs: Vec<PathBuf>,
    /// Additional target metadata for the CLI.
    pub metadata: BTreeMap<String, String>,
}

impl Artifacts {
    /// Create an empty artifact description.
    pub fn new(target: impl Into<String>, profile: Profile) -> Self {
        Self {
            target: target.into(),
            profile,
            runnable: None,
            served_directory: None,
            assets: None,
            outputs: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    /// Attach a runnable command.
    pub fn with_runnable(mut self, runnable: RunCommand) -> Self {
        self.runnable = Some(runnable);
        self
    }

    /// Attach a served directory.
    pub fn with_served_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.served_directory = Some(directory.into());
        self
    }

    /// Attach an asset manifest.
    pub fn with_assets(mut self, assets: AssetManifest) -> Self {
        self.assets = Some(assets);
        self
    }

    /// Add one output path.
    pub fn with_output(mut self, path: impl Into<PathBuf>) -> Self {
        self.outputs.push(path.into());
        self
    }

    /// Add one metadata key/value pair.
    pub fn with_metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }
}

/// A live development session returned by `Target::dev`.
pub struct DevSession {
    url: Option<String>,
    runnable: Option<RunCommand>,
    cleanup: Option<Box<dyn FnOnce() + Send>>,
}

impl Default for DevSession {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for DevSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DevSession")
            .field("url", &self.url)
            .field("runnable", &self.runnable)
            .field("has_cleanup", &self.cleanup.is_some())
            .finish()
    }
}

impl DevSession {
    /// Create an empty development session.
    pub fn new() -> Self {
        Self {
            url: None,
            runnable: None,
            cleanup: None,
        }
    }

    /// Set the URL clients should open.
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Attach a local runnable command.
    pub fn with_runnable(mut self, runnable: RunCommand) -> Self {
        self.runnable = Some(runnable);
        self
    }

    /// Attach a cleanup callback executed on `stop` or drop.
    pub fn with_cleanup(mut self, cleanup: impl FnOnce() + Send + 'static) -> Self {
        self.cleanup = Some(Box::new(cleanup));
        self
    }

    /// The development URL, if any.
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    /// The local runnable command, if any.
    pub fn runnable(&self) -> Option<&RunCommand> {
        self.runnable.as_ref()
    }

    /// Run cleanup and consume the session.
    pub fn stop(mut self) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}

impl Drop for DevSession {
    fn drop(&mut self) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}
