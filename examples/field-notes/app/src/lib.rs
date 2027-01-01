//! Field Notes: the native validation application model.
//!
//! This crate depends only on the `sundae` library facade. The native launcher
//! crate in this workspace consumes it; the validation focus is the vanilla
//! native driver, app-owned sidecar files, form validation, and stale task
//! results after a page unmounts.

pub mod assets;
pub mod routes;
