use crate::{BundleArtifacts, BundleRequest, CompileTargetRequirement, DriverError, Logger};

/// The delivery driver contract.
///
/// Drivers are downstream metaframework libraries. They receive a generic
/// request and a logger, compile the application, and produce an output folder
/// with the runnable/static artifacts.
pub trait Driver: Send + Sync {
    /// The stable driver name used in the CLI and diagnostics.
    fn name(&self) -> &'static str;

    /// The compile target this driver requires. Defaults to the host.
    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Host
    }

    /// Validate a request before Cargo is invoked.
    fn validate(&self, _request: &BundleRequest) -> Result<(), DriverError> {
        Ok(())
    }

    /// Compile and bundle the application into the request's output folder.
    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, DriverError>;
}

/// Validate that `request` matches `driver`'s name and compile-target
/// requirement.
pub fn validate_compile_target(
    driver: &dyn Driver,
    request: &BundleRequest,
) -> Result<(), DriverError> {
    if request.driver != driver.name() {
        return Err(DriverError::new(format!(
            "bundle request names driver `{}` but the selected driver is `{}`",
            request.driver,
            driver.name()
        ))
        .with_help("select the matching driver or update the request name"));
    }
    let found = request
        .compile_target
        .as_deref()
        .unwrap_or(request.host_triple.as_str());
    match driver.compile_target() {
        CompileTargetRequirement::Host => {
            if request
                .compile_target
                .as_deref()
                .is_some_and(|triple| triple != request.host_triple)
            {
                return Err(DriverError::new(format!(
                    "driver `{}` requires a host compilation target; found `{found}`",
                    driver.name()
                ))
                .with_help(format!("use the host triple `{}`", request.host_triple)));
            }
            Ok(())
        }
        CompileTargetRequirement::Exact(required) => {
            if request.compile_target.as_deref() == Some(required) {
                Ok(())
            } else {
                Err(DriverError::new(format!(
                    "driver `{}` requires the `{required}` compilation target; found `{found}`",
                    driver.name()
                ))
                .with_help(format!(
                    "the `{}` driver compiles for `{required}`",
                    driver.name()
                )))
            }
        }
    }
}
