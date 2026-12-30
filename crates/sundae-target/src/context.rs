use std::path::{Path, PathBuf};
use std::time::Duration;

use sundae_build::{
    Config, HookContext, HookPlan, HookRunReport, plan_for_target, run_hooks, run_hooks_incremental,
};

use crate::observe::{DirectoryWatcher, Logger};
use crate::{
    AssetPipeline, BuildRequest, CargoCommand, Debouncer, ReloadBus, TargetError, TargetOptions,
};

/// Context handed to `Target::build`.
pub struct BuildCtx<'a> {
    /// Resolved build request.
    pub request: &'a BuildRequest,
    /// Parsed application configuration including hooks and target tables.
    pub config: &'a Config,
    /// Raw target configuration table for this target.
    pub options: &'a TargetOptions,
    /// Diagnostic sink.
    pub logger: &'a mut dyn Logger,
    /// Reload bus for targets that also support dev reloads.
    pub reload: ReloadBus,
    /// Directory for Sundae build state and manifests.
    pub state_dir: PathBuf,
}

impl<'a> BuildCtx<'a> {
    /// Create a build context.
    pub fn new(
        request: &'a BuildRequest,
        config: &'a Config,
        options: &'a TargetOptions,
        logger: &'a mut dyn Logger,
    ) -> Self {
        Self {
            request,
            config,
            options,
            logger,
            reload: ReloadBus::new(),
            state_dir: request.app_root.join("target").join("sundae"),
        }
    }

    /// Override the state directory.
    pub fn with_state_dir(mut self, state_dir: impl Into<PathBuf>) -> Self {
        self.state_dir = state_dir.into();
        self
    }

    /// Share a reload bus with the caller.
    pub fn with_reload(mut self, reload: ReloadBus) -> Self {
        self.reload = reload;
        self
    }

    /// The state directory.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Log an informational message.
    pub fn info(&mut self, message: &str) {
        self.logger.info(message);
    }

    /// Log a warning.
    pub fn warn(&mut self, message: &str) {
        self.logger.warn(message);
    }

    /// Log an error.
    pub fn error(&mut self, message: &str) {
        self.logger.error(message);
    }

    /// Build the hook execution context for this request.
    pub fn hook_context(&self) -> HookContext {
        HookContext::new(
            &self.request.app_root,
            &self.request.target,
            self.request.profile.as_str(),
            &self.request.output_dir,
            &self.request.manifest_path,
        )
        .with_state_dir(&self.state_dir)
    }

    /// Plan the hooks applicable to this target.
    pub fn hook_plan(&self) -> Result<HookPlan, TargetError> {
        plan_for_target(self.config, &self.request.target)
            .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Run all applicable hooks in dependency order.
    pub fn run_hooks(&mut self) -> Result<HookRunReport, TargetError> {
        let plan = self.hook_plan()?;
        let context = self.hook_context();
        run_hooks(&plan, &context).map_err(|error| TargetError::new(error.to_string()))
    }

    /// Run only hooks whose inputs, outputs, or stamps require execution.
    pub fn run_hooks_incremental(&mut self) -> Result<HookRunReport, TargetError> {
        let plan = self.hook_plan()?;
        let context = self.hook_context();
        run_hooks_incremental(&plan, &context).map_err(|error| TargetError::new(error.to_string()))
    }

    /// Start a Cargo command builder preconfigured for this request.
    pub fn cargo(&self, subcommand: impl Into<String>) -> CargoCommand {
        CargoCommand::new(
            subcommand,
            &self.request.manifest_path,
            self.request.profile,
        )
        .working_dir(&self.request.app_root)
    }

    /// Create an asset pipeline targeting the request output directory.
    pub fn asset_pipeline(&self) -> AssetPipeline {
        AssetPipeline::new(&self.request.output_dir)
    }

    /// Run the pre-compile asset manifest stage for the configured asset root.
    pub fn build_asset_manifest(
        &self,
    ) -> Result<Option<sundae_build::AssetManifestBuild>, TargetError> {
        let manifest_path = self.state_dir.join("assets-manifest.json");
        sundae_build::build_configured_asset_manifest(
            &self.request.app_root,
            self.config,
            &manifest_path,
        )
        .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Copy a release asset manifest into the output directory with hash checks.
    pub fn copy_manifest_assets(
        &self,
        manifest: &sundae_build::AssetManifest,
    ) -> Result<Vec<PathBuf>, TargetError> {
        self.copy_manifest_assets_to(manifest, &self.request.output_dir)
    }

    /// Copy a release asset manifest into a specific directory with hash checks.
    pub fn copy_manifest_assets_to(
        &self,
        manifest: &sundae_build::AssetManifest,
        output_dir: &Path,
    ) -> Result<Vec<PathBuf>, TargetError> {
        sundae_build::copy_manifest_assets(&self.request.app_root, manifest, output_dir)
            .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Create a debouncer for change notifications.
    pub fn debouncer(&self, window: Duration) -> Debouncer {
        Debouncer::new(window)
    }

    /// Create a polling directory watcher.
    pub fn watcher(&self, roots: impl IntoIterator<Item = impl Into<PathBuf>>) -> DirectoryWatcher {
        DirectoryWatcher::new(roots)
    }
}

/// Context handed to `Target::dev`.
pub struct DevCtx<'a> {
    /// Resolved build request.
    pub request: &'a BuildRequest,
    /// Parsed application configuration.
    pub config: &'a Config,
    /// Raw target configuration table for this target.
    pub options: &'a TargetOptions,
    /// Diagnostic sink.
    pub logger: &'a mut dyn Logger,
    /// Reload bus shared with the development server and CLI rebuild loop.
    pub reload: ReloadBus,
    /// Directory for Sundae build state and manifests.
    pub state_dir: PathBuf,
}

impl<'a> DevCtx<'a> {
    /// Create a dev context.
    pub fn new(
        request: &'a BuildRequest,
        config: &'a Config,
        options: &'a TargetOptions,
        logger: &'a mut dyn Logger,
    ) -> Self {
        Self {
            request,
            config,
            options,
            logger,
            reload: ReloadBus::new(),
            state_dir: request.app_root.join("target").join("sundae"),
        }
    }

    /// Override the state directory.
    pub fn with_state_dir(mut self, state_dir: impl Into<PathBuf>) -> Self {
        self.state_dir = state_dir.into();
        self
    }

    /// Share a reload bus with the caller.
    pub fn with_reload(mut self, reload: ReloadBus) -> Self {
        self.reload = reload;
        self
    }

    /// The state directory.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Log an informational message.
    pub fn info(&mut self, message: &str) {
        self.logger.info(message);
    }

    /// Log a warning.
    pub fn warn(&mut self, message: &str) {
        self.logger.warn(message);
    }

    /// Log an error.
    pub fn error(&mut self, message: &str) {
        self.logger.error(message);
    }

    /// Build the hook execution context for this request.
    pub fn hook_context(&self) -> HookContext {
        HookContext::new(
            &self.request.app_root,
            &self.request.target,
            self.request.profile.as_str(),
            &self.request.output_dir,
            &self.request.manifest_path,
        )
        .with_state_dir(&self.state_dir)
    }

    /// Plan the hooks applicable to this target.
    pub fn hook_plan(&self) -> Result<HookPlan, TargetError> {
        plan_for_target(self.config, &self.request.target)
            .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Run all applicable hooks in dependency order.
    pub fn run_hooks(&mut self) -> Result<HookRunReport, TargetError> {
        let plan = self.hook_plan()?;
        let context = self.hook_context();
        run_hooks(&plan, &context).map_err(|error| TargetError::new(error.to_string()))
    }

    /// Run only hooks whose inputs, outputs, or stamps require execution.
    pub fn run_hooks_incremental(&mut self) -> Result<HookRunReport, TargetError> {
        let plan = self.hook_plan()?;
        let context = self.hook_context();
        run_hooks_incremental(&plan, &context).map_err(|error| TargetError::new(error.to_string()))
    }

    /// Start a Cargo command builder preconfigured for this request.
    pub fn cargo(&self, subcommand: impl Into<String>) -> CargoCommand {
        CargoCommand::new(
            subcommand,
            &self.request.manifest_path,
            self.request.profile,
        )
        .working_dir(&self.request.app_root)
    }

    /// Create an asset pipeline targeting the request output directory.
    pub fn asset_pipeline(&self) -> AssetPipeline {
        AssetPipeline::new(&self.request.output_dir)
    }

    /// Run the pre-compile asset manifest stage for the configured asset root.
    pub fn build_asset_manifest(
        &self,
    ) -> Result<Option<sundae_build::AssetManifestBuild>, TargetError> {
        let manifest_path = self.state_dir.join("assets-manifest.json");
        sundae_build::build_configured_asset_manifest(
            &self.request.app_root,
            self.config,
            &manifest_path,
        )
        .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Copy a release asset manifest into the output directory with hash checks.
    pub fn copy_manifest_assets(
        &self,
        manifest: &sundae_build::AssetManifest,
    ) -> Result<Vec<PathBuf>, TargetError> {
        self.copy_manifest_assets_to(manifest, &self.request.output_dir)
    }

    /// Copy a release asset manifest into a specific directory with hash checks.
    pub fn copy_manifest_assets_to(
        &self,
        manifest: &sundae_build::AssetManifest,
        output_dir: &Path,
    ) -> Result<Vec<PathBuf>, TargetError> {
        sundae_build::copy_manifest_assets(&self.request.app_root, manifest, output_dir)
            .map_err(|error| TargetError::new(error.to_string()))
    }

    /// Create a debouncer for change notifications.
    pub fn debouncer(&self, window: Duration) -> Debouncer {
        Debouncer::new(window)
    }

    /// Create a polling directory watcher.
    pub fn watcher(&self, roots: impl IntoIterator<Item = impl Into<PathBuf>>) -> DirectoryWatcher {
        DirectoryWatcher::new(roots)
    }
}
