//! Path rules shared by Sundae's route macro and runtime.
//!
//! This crate owns the restricted path grammar declared by the route table, the
//! normalization applied to lookup targets, and the thin wrapper over
//! [`matchit`] used both for compile-time validation and runtime matching. It
//! has no UI runtime or driver dependencies so a procedural macro and the
//! generated application code cannot disagree about what a path means.
//!
//! # Grammar
//!
//! A path is a sequence of `/`-separated segments. Segments are either:
//!
//! - static text, such as `users`;
//! - a full-segment named capture, such as `{id}`;
//! - a trailing catch-all, such as `{*rest}`, allowed only on page entries.
//!
//! matchit's prefix/suffix captures and escaped brace forms are rejected. A
//! leading or trailing slash is normalized when patterns are parsed or joined;
//! duplicate separators are rejected rather than silently collapsed.

#![forbid(unsafe_code)]

mod error;
mod path_tail;
mod pattern;
mod router;
mod target;

pub use error::{InsertError, MatchError, PathError, PathTailError, ReverseError};
pub use path_tail::PathTail;
pub use pattern::{Pattern, Segment};
pub use router::{Param, Probe, RawMatch, Router};
pub use target::{Target, normalize_path, split_target};
