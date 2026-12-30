use std::fmt;

use sundae_core::AssetStrategy;
use toml::Value;

use crate::config::{ConfigError, TargetOptions};
use crate::{
    Artifacts, BuildCtx, BuildRequest, Capability, CompileTargetRequirement, DevCtx, DevSession,
    Profile, TargetError,
};

/// The delivery target contract: everything between a ready app and a user
/// who can run or open it.
///
/// Both built-in targets and third-party targets implement this same trait;
/// there is no privileged internal target path.
pub trait Target {
    /// The stable target name used in configuration, hooks, and diagnostics.
    fn name(&self) -> &'static str;

    /// The asset delivery strategy for `profile`.
    fn asset_strategy(&self, profile: Profile) -> AssetStrategy;

    /// The compilation target this target requires. Defaults to the host.
    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Host
    }

    /// Coarse capabilities advertised to the CLI and kit.
    fn capabilities(&self) -> &'static [Capability] {
        &[]
    }

    /// Optional in-process validation of the request and raw target configuration.
    ///
    /// Targets normally deserialize [`TargetOptions`] into their own typed
    /// configuration here so invalid configuration fails before hooks or Cargo.
    fn validate_request(
        &self,
        _request: &BuildRequest,
        _options: &TargetOptions,
    ) -> Result<(), TargetError> {
        Ok(())
    }

    /// Build artifacts. Return `Ok(Artifacts)` only after successful assembly.
    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError>;

    /// Start a development session.
    fn dev(&self, _ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError> {
        Err(TargetError::new(format!(
            "target `{}` does not support development mode",
            self.name()
        )))
    }

    /// Run locally produced artifacts.
    fn run(&self, artifacts: &Artifacts) -> Result<(), TargetError> {
        let command = artifacts.runnable.as_ref().ok_or_else(|| {
            TargetError::new(format!(
                "target `{}` produced no local run command",
                self.name()
            ))
        })?;
        let status = command.to_command().status().map_err(|error| {
            TargetError::new(format!(
                "could not run `{}`: {error}",
                command.program.display()
            ))
        })?;
        if status.success() {
            Ok(())
        } else {
            Err(TargetError::new(format!(
                "`{}` exited with status {status}",
                command.program.display()
            )))
        }
    }
}

/// A failure validating a target request or its configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationError {
    /// The `[target.<name>]` section had an invalid shape.
    Config(Box<ConfigError>),
    /// Compile-target, request, or callback validation failed.
    Target(TargetError),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => error.fmt(f),
            Self::Target(error) => write!(f, "error[target]: {error}"),
        }
    }
}

impl std::error::Error for ValidationError {}

impl From<ConfigError> for ValidationError {
    fn from(error: ConfigError) -> Self {
        Self::Config(Box::new(error))
    }
}

impl From<TargetError> for ValidationError {
    fn from(error: TargetError) -> Self {
        Self::Target(error)
    }
}

/// Check the target name and compile target, wrap `[target.<name>]`, and run
/// target validation.
pub fn validate_target(
    target: &dyn Target,
    request: &BuildRequest,
    raw_config: Option<&Value>,
) -> Result<TargetOptions, ValidationError> {
    if request.target != target.name() {
        return Err(ValidationError::Target(
            TargetError::new(format!(
                "build request targets `{}` but the selected target is `{}`",
                request.target,
                target.name()
            ))
            .with_help("select the matching target or update the request name"),
        ));
    }

    validate_compile_target(target, request)?;
    let options = TargetOptions::from_raw(target.name(), raw_config)?;
    target.validate_request(request, &options)?;
    Ok(options)
}

/// Validate only the compilation target requirement for `target`.
pub fn validate_compile_target(
    target: &dyn Target,
    request: &BuildRequest,
) -> Result<(), TargetError> {
    let found = request
        .compile_target
        .as_deref()
        .unwrap_or(request.host_triple.as_str());
    match target.compile_target() {
        CompileTargetRequirement::Host => {
            if request
                .compile_target
                .as_deref()
                .is_some_and(|triple| triple != request.host_triple)
            {
                return Err(TargetError::new(format!(
                    "target `{}` requires a host compilation target; found `{found}`",
                    target.name()
                ))
                .with_help(format!(
                    "omit --target or use the host triple `{}`",
                    request.host_triple
                )));
            }
            Ok(())
        }
        CompileTargetRequirement::Exact(required) => {
            if request.compile_target.as_deref() == Some(required) {
                Ok(())
            } else {
                Err(TargetError::new(format!(
                    "target `{}` requires the `{required}` compilation target; found `{found}`",
                    target.name()
                ))
                .with_help(format!(
                    "use `sundae build --target {}` or select the {} target",
                    target.name(),
                    target.name()
                )))
            }
        }
    }
}
