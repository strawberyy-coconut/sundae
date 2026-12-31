//! Sundae's target contract.
//!
//! A target owns delivery: compiling an application and producing an output
//! folder that contains the runnable or static artifacts plus the assets needed
//! at runtime. Targets are self-contained libraries; the CLI is a tool that
//! calls them through this small contract, and never knows a concrete target.

#![forbid(unsafe_code)]

mod error;
mod logger;
mod profile;
mod target;
mod types;

pub use error::TargetError;
pub use logger::{CaptureLogger, Logger};
pub use profile::Profile;
pub use target::{Target, validate_compile_target};
pub use types::{BundleArtifacts, BundleRequest, CompileTargetRequirement, default_host_triple};
