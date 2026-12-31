//! Web delivery for Sundae.
//!
//! The web target is a downstream metaframework crate: it consumes the
//! `sundae` library facade and owns wasm compilation and static distribution
//! assembly, the browser history driver, and wasm iced WebGL hosting. `sundae
//! bundle` produces a static folder containing `index.html`, `bootstrap.js`,
//! and wasm glue. Static files the app fetches at runtime are the
//! application's responsibility; the target copies no asset directory.

#![forbid(unsafe_code)]

mod browser_driver;
#[cfg(target_arch = "wasm32")]
mod browser_window;
#[cfg(target_arch = "wasm32")]
mod host;
mod target;

pub use browser_driver::{BrowserHistoryBackend, MemoryHistoryBackend, WebDriver};
#[cfg(target_arch = "wasm32")]
pub use browser_window::BrowserWindowBackend;
#[cfg(target_arch = "wasm32")]
pub use host::{iced, run, run_app, run_with_subscription};
pub use target::{WebArtifacts, WebBuild, WebBuildError, WebTarget};
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;
