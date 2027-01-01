//! Browser hosting for Sundae.
//!
//! This crate consumes the `sundae` library facade and owns the browser
//! history implementation and wasm iced WebGL hosting. It does not compile or
//! bundle applications; the application owns its wasm build and hosting
//! document.

#![forbid(unsafe_code)]

mod browser_history;
#[cfg(target_arch = "wasm32")]
mod browser_window;
#[cfg(target_arch = "wasm32")]
mod host;

pub use browser_history::{BrowserHistoryBackend, MemoryHistoryBackend, WebHistory};
#[cfg(target_arch = "wasm32")]
pub use browser_window::BrowserWindowBackend;
#[cfg(target_arch = "wasm32")]
pub use host::{WebConfig, iced, run, run_app, run_with_subscription};
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;
