//! Sundae's application facade.
//!
//! Applications normally depend on this crate only. It re-exports the logical
//! application model from `sundae-core`, the shared path rules from
//! `sundae-routing`, and the procedural macros from `sundae-macros`.

#![forbid(unsafe_code)]

// Lets generated code use `::sundae::...` even inside this crate itself.
extern crate self as sundae;

pub use sundae_core::*;
#[cfg(feature = "kit")]
pub use sundae_kit::*;
pub use sundae_macros::{asset, routes};
pub use sundae_routing::{
    InsertError, MatchError, Param, PathError, PathTail, PathTailError, Pattern, Probe, RawMatch,
    ReverseError, Router, Segment, Target, normalize_path, split_target,
};

/// Conversion accepted for the output of generated page and layout `view` calls.
///
/// This exists so a wrong `view` return type produces a targeted diagnostic
/// instead of an obscure iterator error. Application code normally returns a
/// kit [`View`] directly and never names this trait.
#[cfg(feature = "kit")]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `view` output for a page or layout",
    note = "`view` should return `sundae::View<Message>` (owned, no lifetime annotations); borrowed `sundae::Element<'_, Message>` is supported as an opt-in; build elements from kit widgets and finish with `.into()`"
)]
pub trait ViewOutput<Message> {
    /// Convert this output into a kit element with any shorter lifetime.
    fn into_view_output<'a>(self) -> sundae_kit::Element<'a, Message>
    where
        Self: 'a;
}

#[cfg(feature = "kit")]
impl<'view, Message> ViewOutput<Message> for sundae_kit::Element<'view, Message> {
    fn into_view_output<'out>(self) -> sundae_kit::Element<'out, Message>
    where
        Self: 'out,
    {
        self
    }
}

/// Implementation details referenced by macro expansions.
///
/// This module is not part of the public API and may change with any Sundae
/// release.
#[doc(hidden)]
pub mod __private {
    pub use sundae_core::{Capture, InstanceKey, NodeId, RouteChain, parse_capture};
    pub use sundae_routing::{MatchError, PathTail, Pattern, Router};
}
