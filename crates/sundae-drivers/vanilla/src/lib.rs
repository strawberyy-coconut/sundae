//! Native desktop hosting for Sundae.
//!
//! This crate consumes the `sundae` library facade and owns the native
//! history implementation and the iced window host. It does not compile or
//! bundle applications; ordinary Cargo tooling owns that.

#![forbid(unsafe_code)]

mod history;
mod host;

pub use history::NativeHistory;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{WindowConfig, iced, run, run_app, run_with_subscription};
