use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Profile;

/// A reusable builder for a target-owned Cargo invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoCommand {
    subcommand: String,
    manifest_path: PathBuf,
    profile: Profile,
    target: Option<String>,
    features: Vec<String>,
    no_default_features: bool,
    package: Option<String>,
    extra_args: Vec<String>,
    env: BTreeMap<String, String>,
    working_dir: Option<PathBuf>,
}

impl CargoCommand {
    /// Create a builder for a Cargo subcommand such as `build` or `run`.
    pub fn new(
        subcommand: impl Into<String>,
        manifest_path: impl Into<PathBuf>,
        profile: Profile,
    ) -> Self {
        Self {
            subcommand: subcommand.into(),
            manifest_path: manifest_path.into(),
            profile,
            target: None,
            features: Vec::new(),
            no_default_features: false,
            package: None,
            extra_args: Vec::new(),
            env: BTreeMap::new(),
            working_dir: None,
        }
    }

    /// Create a `cargo build` command.
    pub fn build(manifest_path: impl Into<PathBuf>, profile: Profile) -> Self {
        Self::new("build", manifest_path, profile)
    }

    /// Create a `cargo run` command.
    pub fn run(manifest_path: impl Into<PathBuf>, profile: Profile) -> Self {
        Self::new("run", manifest_path, profile)
    }

    /// Set the explicit compilation target triple.
    pub fn target(mut self, triple: impl Into<String>) -> Self {
        self.target = Some(triple.into());
        self
    }

    /// Enable one Cargo feature.
    pub fn feature(mut self, feature: impl Into<String>) -> Self {
        self.features.push(feature.into());
        self
    }

    /// Enable several Cargo features.
    pub fn features(mut self, features: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.features.extend(features.into_iter().map(Into::into));
        self
    }

    /// Disable default features for the selected package.
    pub fn no_default_features(mut self) -> Self {
        self.no_default_features = true;
        self
    }

    /// Select a workspace package.
    pub fn package(mut self, package: impl Into<String>) -> Self {
        self.package = Some(package.into());
        self
    }

    /// Append a raw Cargo argument.
    pub fn arg(mut self, argument: impl Into<String>) -> Self {
        self.extra_args.push(argument.into());
        self
    }

    /// Set an environment variable for the Cargo process.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Set the working directory for the Cargo process.
    pub fn working_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_dir = Some(directory.into());
        self
    }

    /// The program arguments after `cargo`.
    pub fn args(&self) -> Vec<String> {
        let mut args = vec![self.subcommand.clone()];
        args.push("--manifest-path".to_owned());
        args.push(self.manifest_path.display().to_string());
        if self.profile.is_release() {
            args.push("--release".to_owned());
        }
        if let Some(target) = &self.target {
            args.push("--target".to_owned());
            args.push(target.clone());
        }
        if let Some(package) = &self.package {
            args.push("--package".to_owned());
            args.push(package.clone());
        }
        if self.no_default_features {
            args.push("--no-default-features".to_owned());
        }
        if !self.features.is_empty() {
            args.push("--features".to_owned());
            args.push(self.features.join(","));
        }
        args.extend(self.extra_args.iter().cloned());
        args
    }

    /// Build a runnable [`Command`].
    pub fn to_command(&self) -> Command {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut command = Command::new(cargo);
        command.args(self.args());
        if let Some(directory) = &self.working_dir {
            command.current_dir(directory);
        }
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }

    /// The manifest path used by this command.
    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_deterministic_cargo_arguments() {
        let command = CargoCommand::build("/tmp/app/Cargo.toml", Profile::Release)
            .target("wasm32-unknown-unknown")
            .feature("web")
            .feature("extra")
            .no_default_features()
            .package("app")
            .arg("--message-format=json")
            .env("SUNDAE_TEST", "1")
            .working_dir("/tmp/app");
        assert_eq!(
            command.args(),
            [
                "build",
                "--manifest-path",
                "/tmp/app/Cargo.toml",
                "--release",
                "--target",
                "wasm32-unknown-unknown",
                "--package",
                "app",
                "--no-default-features",
                "--features",
                "web,extra",
                "--message-format=json",
            ]
        );
        let std_command = command.to_command();
        assert_eq!(std_command.get_current_dir(), Some(Path::new("/tmp/app")));
    }

    #[test]
    fn debug_builds_omit_release_flag() {
        let command = CargoCommand::run("Cargo.toml", Profile::Debug);
        assert_eq!(command.args(), ["run", "--manifest-path", "Cargo.toml"]);
    }
}
