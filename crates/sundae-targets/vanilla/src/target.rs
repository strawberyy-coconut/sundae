use std::fs;
use std::path::{Path, PathBuf};

use sundae_target::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Logger, Profile, Target, TargetError,
};

/// Native desktop bundle target.
///
/// Compiles the host application with Cargo and writes an output folder with
/// the executable and a copy of `<app_root>/assets` beside it. Run the binary
/// from the output folder so cwd-relative asset lookups find `assets/...`.
#[derive(Clone, Debug, Default)]
pub struct NativeTarget {
    /// Cargo package to build (defaults to the manifest package).
    pub package: Option<String>,
    /// Binary name (defaults to the package name).
    pub binary: Option<String>,
    /// Cargo features to enable.
    pub features: Vec<String>,
    /// Disable default features.
    pub no_default_features: bool,
}

impl NativeTarget {
    /// Create a target with default package detection.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Target for NativeTarget {
    fn name(&self) -> &'static str {
        "vanilla"
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Host
    }

    fn validate(&self, request: &BundleRequest) -> Result<(), TargetError> {
        if !request.manifest_path.is_file() {
            return Err(TargetError::new(format!(
                "could not find package manifest `{}`",
                request.manifest_path.display()
            ))
            .with_help("pass --manifest-path <path/to/Cargo.toml>"));
        }
        Ok(())
    }

    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, TargetError> {
        let plan = self.prepare_plan(request)?;
        log.info(&format!(
            "building native application `{}` for {:?}",
            plan.package, request.profile
        ));

        let build_dir = request
            .app_root
            .join("target")
            .join("sundae-vanilla-target-build");
        let mut cargo = std::process::Command::new("cargo");
        cargo
            .arg("build")
            .arg("--manifest-path")
            .arg(&request.manifest_path)
            .arg("--target-dir")
            .arg(&build_dir)
            .arg("--package")
            .arg(&plan.package);
        if request.profile == Profile::Release {
            cargo.arg("--release");
        }
        if !self.features.is_empty() {
            cargo.arg("--features").arg(self.features.join(","));
        }
        if self.no_default_features {
            cargo.arg("--no-default-features");
        }
        let status = cargo.status().map_err(|error| {
            TargetError::new(format!("could not run cargo build: {error}"))
                .with_help("ensure Cargo is installed and available on PATH")
        })?;
        if !status.success() {
            return Err(TargetError::new(format!(
                "cargo build failed with status {status}"
            )));
        }

        let binary_path = plan.binary_path(&build_dir, request.profile);
        if !binary_path.is_file() {
            return Err(TargetError::new(format!(
                "cargo build succeeded but expected binary `{}` was not produced",
                binary_path.display()
            ))
            .with_help("check the package and binary names in Cargo.toml"));
        }

        fs::create_dir_all(&request.output_dir).map_err(|error| {
            TargetError::new(format!(
                "could not create output directory `{}`: {error}",
                request.output_dir.display()
            ))
        })?;
        let bundled_binary = request.output_dir.join(executable_name(&plan.binary));
        fs::copy(&binary_path, &bundled_binary).map_err(|error| {
            TargetError::new(format!(
                "could not copy binary to `{}`: {error}",
                bundled_binary.display()
            ))
        })?;
        let mut outputs = vec![bundled_binary.clone()];

        let assets_source = request.app_root.join("assets");
        if assets_source.is_dir() {
            copy_dir(
                &assets_source,
                &request.output_dir.join("assets"),
                &mut outputs,
            )?;
        }

        let mut artifacts = BundleArtifacts::new(self.name(), request.profile, &request.output_dir)
            .with_metadata("package", plan.package.clone())
            .with_metadata("binary", plan.binary.clone());
        for output in outputs {
            artifacts = artifacts.with_output(output);
        }
        log.info(&format!(
            "bundled native application at `{}`",
            request.output_dir.display()
        ));
        Ok(artifacts)
    }
}

struct NativeBuildPlan {
    package: String,
    binary: String,
}

impl NativeBuildPlan {
    fn binary_path(&self, build_dir: &Path, profile: Profile) -> PathBuf {
        build_dir
            .join(profile.as_str())
            .join(executable_name(&self.binary))
    }
}

impl NativeTarget {
    fn prepare_plan(&self, request: &BundleRequest) -> Result<NativeBuildPlan, TargetError> {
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
        let package = self
            .package
            .clone()
            .or_else(|| manifest_package.map(str::to_owned))
            .ok_or_else(|| {
                TargetError::new(format!(
                    "could not determine a package name from `{}`",
                    request.manifest_path.display()
                ))
                .with_help("set NativeTarget::package for workspace manifests")
            })?;
        let binary = self.binary.clone().unwrap_or_else(|| package.clone());
        Ok(NativeBuildPlan { package, binary })
    }
}

fn executable_name(binary: &str) -> String {
    if cfg!(windows) && !binary.ends_with(".exe") {
        format!("{binary}.exe")
    } else {
        binary.to_owned()
    }
}

fn copy_dir(source: &Path, target: &Path, outputs: &mut Vec<PathBuf>) -> Result<(), TargetError> {
    fs::create_dir_all(target).map_err(|error| {
        TargetError::new(format!(
            "could not create asset directory `{}`: {error}",
            target.display()
        ))
    })?;
    let entries = fs::read_dir(source).map_err(|error| {
        TargetError::new(format!(
            "could not read asset directory `{}`: {error}",
            source.display()
        ))
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| TargetError::new(error.to_string()))?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &destination, outputs)?;
        } else {
            fs::copy(&path, &destination).map_err(|error| {
                TargetError::new(format!(
                    "could not copy asset `{}` to `{}`: {error}",
                    path.display(),
                    destination.display()
                ))
            })?;
            outputs.push(destination);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
        };
        assert_eq!(
            plan.binary_path(Path::new("/tmp/out/build"), Profile::Debug),
            Path::new("/tmp/out/build/debug").join(executable_name("demo"))
        );
    }
}
