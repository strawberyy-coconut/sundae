//! Field Notes: the native validation application.
//!
//! This crate depends only on the `sundae` library facade and the
//! `sundae-vanilla-driver` host; the validation focus is the vanilla native
//! driver, app-owned sidecar files, form validation, and stale task results
//! after a page unmounts.

pub mod assets;
pub mod routes;
