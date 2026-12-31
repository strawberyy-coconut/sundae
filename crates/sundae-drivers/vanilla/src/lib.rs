//! Native desktop delivery for Sundae.
//!
//! The native driver is a downstream metaframework crate: it consumes the
//! `sundae` library facade and owns the native history implementation, the
//! iced window host, and the bundle step that compiles the application and
//! writes its executable into an output directory.

#![forbid(unsafe_code)]

mod driver;
mod history;
mod host;

pub use driver::VanillaDriver;
pub use history::NativeHistory;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{WindowConfig, iced, run, run_app, run_with_subscription};
