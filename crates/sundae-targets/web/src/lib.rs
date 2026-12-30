//! Web delivery for Sundae.
//!
//! The web target owns wasm compilation for `wasm32-unknown-unknown`, static
//! distribution assembly (hosting document, bootstrap script, wasm module,
//! content-addressed assets), and a localhost development server with a reload
//! generation endpoint. It uses the public [`sundae_target::Target`] toolbox
//! like any third-party target.

#![forbid(unsafe_code)]

mod browser_driver;
#[cfg(target_arch = "wasm32")]
mod browser_window;
#[cfg(target_arch = "wasm32")]
mod capabilities;
mod dev_server;
#[cfg(target_arch = "wasm32")]
mod host;
mod target;

pub use browser_driver::{BrowserHistoryBackend, MemoryHistoryBackend, WebDriver};
#[cfg(target_arch = "wasm32")]
pub use browser_window::BrowserWindowBackend;
#[cfg(target_arch = "wasm32")]
pub use capabilities::{WebClipboard, WebClock, WebEnvironment, WebHttp, WebStorage, capabilities};
pub use dev_server::DevServer;
#[cfg(target_arch = "wasm32")]
pub use host::{iced, run, run_app, run_with_subscription};
pub use target::WebTarget;
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;
