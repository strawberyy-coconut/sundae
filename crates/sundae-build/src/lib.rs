//! Sundae's build-hook library.
//!
//! This crate owns parsing and validation of `sundae.toml` hooks, dependency
//! ordering, portable argv execution with process cleanup, stamps and manifests
//! for incremental builds, and the build-script pre-compile entry point. It
//! has no UI runtime or delivery-target dependencies, so it can be used from a
//! plain `build.rs` as well as from the CLI.

#![forbid(unsafe_code)]

mod asset_manifest;
mod config;
mod dev;
mod plan;
mod run;

pub use asset_manifest::{
    AssetManifest, AssetManifestBuild, AssetManifestEntry, build_asset_manifest,
    build_configured_asset_manifest, collect_configured_assets, copy_manifest_assets, hash_hex,
    hashed_asset_name, media_type_for,
};
pub use config::{AppConfig, Config, ConfigError, Hook};
pub use dev::{DevHook, restart_backoff};
pub use plan::{HookPlan, PlanError, plan_for_target, plan_hooks};
pub use run::{
    BuildError, ENV_MANIFEST_PATH, ENV_OUT_DIR, ENV_PROFILE, ENV_TARGET, HookContext, HookError,
    HookManifest, HookManifestEntry, HookOutcome, HookRunReport, InputSnapshot, PreCompileReport,
    hook_manifest_path, hook_needs_run, prepare_pre_compile, run_hooks, run_hooks_incremental,
};
