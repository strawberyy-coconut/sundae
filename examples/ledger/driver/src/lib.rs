//! A custom platform driver for Sundae applications.
//!
//! This crate lives outside `crates/sundae-drivers/` and consumes only the
//! public `sundae` facade plus `iced`. It owns the full current driver surface:
//!
//! - an iced host loop (`run_app`, `run`, `run_with_subscription`);
//! - typed Rust configuration ([`Config`]);
//! - a platform [`History`] implementation ([`PersistentHistory`]) with
//!   different semantics from the built-in drivers: the stack and cursor are
//!   written to a small text file after every change and restored on the next
//!   launch;
//! - re-exported `iced` for applications that need its types.
//!
//! It never depends on `sundae-core`, `sundae-macros`, `sundae-routing`, or
//! any private library entry point.

#![forbid(unsafe_code)]

mod history;
mod host;

pub use history::PersistentHistory;
pub use host::{Config, iced, run, run_app, run_with_subscription};
