//! Web delivery for Sundae.
//!
//! The web driver is a downstream metaframework crate: it consumes the
//! `sundae` library facade and owns wasm compilation and static distribution
//! assembly, the browser history implementation, and wasm iced WebGL hosting.
//! `sundae bundle` produces a static folder containing `index.html`,
//! `bootstrap.js`, and wasm glue. Static files the app fetches at runtime are
//! the application's responsibility; the driver copies no asset directory.

#![forbid(unsafe_code)]

mod browser_history;
#[cfg(target_arch = "wasm32")]
mod browser_window;
mod driver;
#[cfg(target_arch = "wasm32")]
mod host;

pub use browser_history::{BrowserHistoryBackend, MemoryHistoryBackend, WebHistory};
#[cfg(target_arch = "wasm32")]
pub use browser_window::BrowserWindowBackend;
pub use driver::{WebArtifacts, WebBuild, WebBuildError, WebDriver};
#[cfg(target_arch = "wasm32")]
pub use host::{iced, run, run_app, run_with_subscription};
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;
