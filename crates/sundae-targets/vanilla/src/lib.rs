//! Native desktop delivery for Sundae.
//!
//! The native target is a self-contained library: it owns the native history
//! driver, the iced window host, the working-directory asset strategy, and the
//! bundle step that writes an executable plus its `assets/` folder into an
//! output directory.

#![forbid(unsafe_code)]

mod driver;
mod host;
mod target;

pub use driver::NativeDriver;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{WindowConfig, iced, run, run_app, run_with_subscription};
pub use sundae_core::Cwd as NativeAssets;
pub use target::NativeTarget;
