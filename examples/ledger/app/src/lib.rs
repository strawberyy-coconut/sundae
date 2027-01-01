//! Ledger: the custom-driver validation application model.
//!
//! This crate depends only on the `sundae` facade (plus `futures` for the
//! app-owned ticker stream). The launcher crate pairs it with the custom
//! `ledger-driver` crate under `examples/ledger/driver`, which owns the iced
//! host loop, typed configuration, and a file-persisted `History`.
//!
//! Validation focus: a complete driver built on the public facade alone,
//! persisted history across relaunches, a page-owned subscription that drops
//! on unmount, app-owned sidecar and embedded assets, and zero
//! `sundae::__private` imports.

pub mod assets;
pub mod routes;
pub mod ticker;
