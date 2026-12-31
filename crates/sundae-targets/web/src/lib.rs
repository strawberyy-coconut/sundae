//! Web delivery for Sundae.
//!
//! The web target is a self-contained library: it owns wasm compilation and
//! static distribution assembly, the browser history driver, wasm iced WebGL
//! hosting, and the URL asset strategy. `sundae bundle` produces a static
//! folder containing `index.html`, `bootstrap.js`, wasm glue, and the app's
//! `assets/` directory.

#![forbid(unsafe_code)]

mod asset;
mod browser_driver;
#[cfg(target_arch = "wasm32")]
mod browser_window;
#[cfg(target_arch = "wasm32")]
mod host;
mod target;

pub use asset::Url;
pub use browser_driver::{BrowserHistoryBackend, MemoryHistoryBackend, WebDriver};
#[cfg(target_arch = "wasm32")]
pub use browser_window::BrowserWindowBackend;
#[cfg(target_arch = "wasm32")]
pub use host::{iced, run, run_app, run_with_subscription};
pub use target::{WebArtifacts, WebBuild, WebBuildError, WebTarget};
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;
