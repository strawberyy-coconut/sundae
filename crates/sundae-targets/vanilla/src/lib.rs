//! Native desktop delivery for Sundae.
//!
//! The native target is a downstream metaframework crate: it consumes the
//! `sundae` library facade and owns the native history driver, the iced window
//! host, and the bundle step that compiles the application and writes its
//! executable into an output directory.

#![forbid(unsafe_code)]

mod driver;
mod host;
mod target;

pub use driver::NativeDriver;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{WindowConfig, iced, run, run_app, run_with_subscription};
pub use target::NativeTarget;
