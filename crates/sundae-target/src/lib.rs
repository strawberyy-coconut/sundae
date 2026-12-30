//! Sundae's target contract and build/dev toolbox.
//!
//! A target owns delivery: compilation flags, asset strategy, artifact layout,
//! development server or process supervision, and run instructions. Built-in
//! and third-party targets implement the same [`Target`] trait using the
//! toolbox in [`BuildCtx`] and [`DevCtx`].

#![forbid(unsafe_code)]

mod assets;
mod cargo;
mod config;
mod context;
mod error;
pub mod external;
mod observe;
mod profile;
mod target;
mod types;

pub use assets::{AssetManifest, AssetManifestEntry, AssetPipeline, hash_hex};
pub use cargo::CargoCommand;
pub use config::{ConfigError, TargetOptions};
pub use context::{BuildCtx, DevCtx};
pub use error::TargetError;
pub use observe::{
    CaptureLogger, Debouncer, DirectoryWatcher, LogLevel, LogRecord, Logger, ReloadBus,
    ReloadSubscription,
};
pub use profile::Profile;
pub use target::{Target, ValidationError, validate_compile_target, validate_target};
pub use types::{
    Artifacts, BuildRequest, Capability, CompileTargetRequirement, DevSession, RunCommand,
    default_host_triple,
};
