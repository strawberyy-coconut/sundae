//! Native desktop delivery for Sundae.
//!
//! The native target owns compilation for the host, embedded asset strategy,
//! runnable artifact discovery, and the native history driver. It uses the
//! public [`sundae_target::Target`] toolbox like any third-party target.

#![forbid(unsafe_code)]

mod driver;
mod host;
mod supervisor;
mod target;

pub use driver::NativeDriver;
#[cfg(not(target_arch = "wasm32"))]
pub use host::{iced, run, run_app, run_with_subscription, window_title};
pub use supervisor::{NativeSupervisor, SupervisorConfig};
pub use target::NativeTarget;
