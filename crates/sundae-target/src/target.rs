use crate::{BundleArtifacts, BundleRequest, CompileTargetRequirement, Logger, TargetError};

/// The delivery target contract.
///
/// Targets are self-contained libraries. They receive a generic request and a
/// logger, compile the application, and produce an output folder with the
/// runnable/static artifacts and the assets needed at runtime.
pub trait Target: Send + Sync {
    /// The stable target name used in configuration and diagnostics.
    fn name(&self) -> &'static str;

    /// The compilation target this target requires. Defaults to the host.
    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Host
    }

    /// Validate a request before Cargo is invoked.
    fn validate(&self, _request: &BundleRequest) -> Result<(), TargetError> {
        Ok(())
    }

    /// Compile and bundle the application into the request's output folder.
    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, TargetError>;
}

/// Validate that `request` matches `target`'s name and compile-target
/// requirement.
pub fn validate_compile_target(
    target: &dyn Target,
    request: &BundleRequest,
) -> Result<(), TargetError> {
    if request.target != target.name() {
        return Err(TargetError::new(format!(
            "bundle request targets `{}` but the selected target is `{}`",
            request.target,
            target.name()
        ))
        .with_help("select the matching target or update the request name"));
    }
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
                    "omit --target-triple or use the host triple `{}`",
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
                    "the `{}` target compiles for `{required}`",
                    target.name()
                )))
            }
        }
    }
}
