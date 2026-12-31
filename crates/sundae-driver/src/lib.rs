//! Sundae's delivery driver contract.
//!
//! This crate belongs to the downstream metaframework layer. A driver owns
//! delivery: compiling an application and producing an output folder that
//! contains the runnable or static artifacts. Drivers are self-contained
//! libraries; the CLI is a tool that calls them through this small contract,
//! and never knows a concrete driver.

#![forbid(unsafe_code)]

mod driver;
mod error;
mod logger;
mod profile;
mod types;

pub use driver::{Driver, validate_compile_target};
pub use error::DriverError;
pub use logger::{CaptureLogger, Logger};
pub use profile::Profile;
pub use types::{BundleArtifacts, BundleRequest, CompileTargetRequirement, default_host_triple};
