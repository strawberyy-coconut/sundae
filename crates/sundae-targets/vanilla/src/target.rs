use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use sundae_core::AssetStrategy;
use sundae_target::{
    Artifacts, BuildCtx, BuildRequest, Capability, CargoCommand, DevCtx, DevSession, Profile,
    RunCommand, Target, TargetError, TargetOptions,
};

use crate::supervisor::{NativeSupervisor, SupervisorConfig};

/// The native desktop delivery target.
///
/// The target compiles the current application for the host, embeds assets in
/// the binary, and reports the produced executable as a runnable artifact.
#[derive(Clone, Debug)]
pub struct NativeTarget;

impl NativeTarget {
    /// Create a native target.
    pub fn new() -> Self {
        Self
    }
}

impl Default for NativeTarget {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct NativeConfig {
    window_title: String,
    package: Option<String>,
    binary: Option<String>,
    features: Vec<String>,
    no_default_features: bool,
}

impl Default for NativeConfig {
    fn default() -> Self {
        Self {
            window_title: "Sundae".to_owned(),
            package: None,
            binary: None,
            features: Vec::new(),
            no_default_features: false,
        }
    }
}

fn parse_config(options: &TargetOptions) -> Result<NativeConfig, TargetError> {
    options.deserialize()
}

impl Target for NativeTarget {
    fn name(&self) -> &'static str {
        "vanilla"
    }

    fn asset_strategy(&self, _profile: Profile) -> AssetStrategy {
        AssetStrategy::Embed
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[
            Capability::EmbeddedAssets,
            Capability::Clipboard,
            Capability::FileDialog,
        ]
    }

    fn validate_request(
        &self,
        request: &BuildRequest,
        options: &TargetOptions,
    ) -> Result<(), TargetError> {
        if !request.manifest_path.is_file() {
            return Err(TargetError::new(format!(
                "could not find package manifest `{}`",
                request.manifest_path.display()
            ))
            .with_help("run the vanilla target from an application package or workspace"));
        }
        parse_config(options)?;
        Ok(())
    }

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError> {
        let config = parse_config(ctx.options)?;
        ctx.info("building native target");
        let hooks = ctx.run_hooks()?;
        let hook_names = hooks.executed().join(",");
        let asset_manifest = ctx.build_asset_manifest()?.map(|build| build.manifest_path);

        let (plan, binary_path) = build_binary(
            ctx.request,
            &config,
            ctx.cargo("build"),
            asset_manifest.clone(),
        )?;
        let window_title = config.window_title;

        let mut artifacts = Artifacts::new(self.name(), ctx.request.profile)
            .with_runnable(
                RunCommand::new(&binary_path)
                    .working_dir(&ctx.request.app_root)
                    .env("SUNDAE_WINDOW_TITLE", &window_title),
            )
            .with_output(&binary_path)
            .with_metadata("package", plan.package.as_str())
            .with_metadata("binary", plan.binary.as_str())
            .with_metadata("window_title", window_title)
            .with_metadata("hooks", hook_names);
        if let Some(manifest) = asset_manifest {
            artifacts = artifacts.with_metadata("asset_manifest", manifest.display().to_string());
        }
        Ok(artifacts)
    }

    fn dev(&self, ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError> {
        let config = parse_config(ctx.options)?;
        ctx.info("building native target for development");
        ctx.run_hooks()?;
        let asset_manifest = ctx.build_asset_manifest()?.map(|build| build.manifest_path);
        let (plan, binary_path) =
            build_binary(ctx.request, &config, ctx.cargo("build"), asset_manifest)?;
        let runnable = RunCommand::new(&binary_path)
            .working_dir(&ctx.request.app_root)
            .env("SUNDAE_WINDOW_TITLE", config.window_title);
        let cargo = configure_cargo(ctx.cargo("build"), &plan);
        let supervisor = NativeSupervisor::start(SupervisorConfig::new(
            ctx.request.app_root.clone(),
            ctx.request.output_dir.clone(),
            ctx.request.manifest_path.clone(),
            binary_path,
            ctx.request.profile,
            cargo,
            runnable,
        ))?;
        ctx.info("native dev supervisor started");
        Ok(DevSession::new().with_cleanup(move || supervisor.stop()))
    }
}

#[derive(Clone, Debug)]
struct NativeBuildPlan {
    package: String,
    binary: String,
    features: Vec<String>,
    no_default_features: bool,
    build_dir: PathBuf,
}

impl NativeBuildPlan {
    fn binary_path(&self, profile: Profile) -> PathBuf {
        self.build_dir
            .join(profile.as_str())
            .join(executable_name(&self.binary))
    }
}

fn prepare_plan(
    request: &BuildRequest,
    config: &NativeConfig,
) -> Result<NativeBuildPlan, TargetError> {
    let source = fs::read_to_string(&request.manifest_path).map_err(|error| {
        TargetError::new(format!(
            "could not read package manifest `{}`: {error}",
            request.manifest_path.display()
        ))
    })?;
    let manifest: toml::Value = toml::from_str(&source).map_err(|error| {
        TargetError::new(format!(
            "could not parse package manifest `{}`: {error}",
            request.manifest_path.display()
        ))
    })?;
    let manifest_package = manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str);
    let package = config
        .package
        .clone()
        .or_else(|| manifest_package.map(str::to_owned))
        .ok_or_else(|| {
            TargetError::new(format!(
                "could not determine a package name from `{}`",
                request.manifest_path.display()
            ))
            .with_help("set `package` under [target.vanilla] for workspace manifests")
        })?;
    let binary = config.binary.clone().unwrap_or_else(|| package.clone());
    let features = config.features.clone();
    let no_default_features = config.no_default_features;
    Ok(NativeBuildPlan {
        package,
        binary,
        features,
        no_default_features,
        build_dir: request.output_dir.join("build"),
    })
}

fn configure_cargo(command: CargoCommand, plan: &NativeBuildPlan) -> CargoCommand {
    let mut command = command
        .arg("--target-dir")
        .arg(plan.build_dir.display().to_string())
        .package(plan.package.clone());
    if !plan.features.is_empty() {
        command = command.features(plan.features.clone());
    }
    if plan.no_default_features {
        command = command.no_default_features();
    }
    command
}

fn build_binary(
    request: &BuildRequest,
    config: &NativeConfig,
    cargo: CargoCommand,
    asset_manifest: Option<PathBuf>,
) -> Result<(NativeBuildPlan, PathBuf), TargetError> {
    let plan = prepare_plan(request, config)?;
    let mut cargo = configure_cargo(cargo, &plan);
    if let Some(manifest) = &asset_manifest {
        cargo = cargo.env("SUNDAE_ASSET_MANIFEST", manifest.display().to_string());
    }
    let status = cargo.to_command().status().map_err(|error| {
        TargetError::new(format!(
            "could not run cargo build for target `vanilla`: {error}"
        ))
        .with_help("ensure Cargo is installed and available on PATH")
    })?;
    if !status.success() {
        return Err(TargetError::new(format!(
            "cargo build for target `vanilla` failed with status {status}"
        )));
    }
    let binary_path = plan.binary_path(request.profile);
    if !binary_path.is_file() {
        return Err(TargetError::new(format!(
            "cargo build succeeded but expected binary `{}` was not produced",
            binary_path.display()
        ))
        .with_help(
            "check the `package`, `binary`, and `features` options under [target.vanilla]",
        ));
    }
    Ok((plan, binary_path))
}

fn executable_name(binary: &str) -> String {
    if cfg!(windows) && !binary.ends_with(".exe") {
        format!("{binary}.exe")
    } else {
        binary.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn executable_name_uses_platform_suffix() {
        let name = executable_name("demo");
        if cfg!(windows) {
            assert_eq!(name, "demo.exe");
        } else {
            assert_eq!(name, "demo");
        }
        assert_eq!(executable_name("demo.exe"), "demo.exe");
    }

    #[test]
    fn binary_path_is_profile_scoped() {
        let plan = NativeBuildPlan {
            package: "demo".to_owned(),
            binary: "demo".to_owned(),
            features: Vec::new(),
            no_default_features: false,
            build_dir: Path::new("/tmp/out/build").to_path_buf(),
        };
        assert_eq!(
            plan.binary_path(Profile::Debug),
            Path::new("/tmp/out/build/debug").join(executable_name("demo"))
        );
        assert_eq!(
            plan.binary_path(Profile::Release),
            Path::new("/tmp/out/build/release").join(executable_name("demo"))
        );
    }

    #[test]
    fn configure_cargo_adds_target_dir_package_and_features() {
        let plan = NativeBuildPlan {
            package: "demo".to_owned(),
            binary: "demo".to_owned(),
            features: vec!["extra".to_owned()],
            no_default_features: true,
            build_dir: Path::new("/tmp/out/build").to_path_buf(),
        };
        let command = configure_cargo(CargoCommand::build("Cargo.toml", Profile::Debug), &plan);
        let args = command.args();
        assert!(args.contains(&"--target-dir".to_owned()));
        assert!(args.contains(&"/tmp/out/build".to_owned()));
        assert!(args.contains(&"--package".to_owned()));
        assert!(args.contains(&"demo".to_owned()));
        assert!(args.contains(&"--features".to_owned()));
        assert!(args.contains(&"extra".to_owned()));
        assert!(args.contains(&"--no-default-features".to_owned()));
    }
}
