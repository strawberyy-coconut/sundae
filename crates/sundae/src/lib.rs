//! Sundae's application facade.
//!
//! Applications normally depend on this crate only. It re-exports the logical
//! application model from `sundae-core`, the shared path rules from
//! `sundae-routing`, the procedural macros from `sundae-macros`, and the iced
//! widget module used to build views.

#![forbid(unsafe_code)]

// Lets generated code use `::sundae::...` even inside this crate itself.
extern crate self as sundae;

pub use iced_widget::core::{
    Alignment, Background, Border, Color, ContentFit, Length, Padding, Pixels, Shadow, alignment,
    border,
};
pub use sundae_core::{
    Capture, Cmd, ConflictPolicy, Delivery, Extractor, FromRef, Guard, GuardResolution,
    HasCaptures, HasLayout, HasPathTail, HasQuery, HasRouteInfo, HasShared, History, HistoryAction,
    HistoryEvent, HostedApp, InitNavigationLimitExceeded, InstanceId, InstanceIdAllocator,
    InstanceKey, InstanceSet, LayoutOwner, LiveInstance, MAX_GUARD_REDIRECTS,
    MAX_INIT_NAVIGATION_HOPS, MemoryHistory, Nav, NavAccumulator, NavConflict, NavTarget, NodeId,
    NodeKind, Path, Query, QueryError, RedirectLoop, RouteChain, RouteInfo, RouteNode, RouteTree,
    RuntimeApp, Scope, Subscription, Task, TransitionOutcome, TransitionPlan, TreeError,
    TurnEffects, UpstreamFromLayout, UpstreamTarget, drain_upstream, plan_transition,
    resolve_guards, run_turn,
};
pub use sundae_macros::{layout, page, routes};
pub use sundae_routing::{
    InsertError, MatchError, Param, PathError, PathTail, PathTailError, Pattern, Probe, RawMatch,
    ReverseError, Router, Segment, Target, normalize_path, split_target,
};

/// Re-exported iced widgets for building views.
///
/// Sundae adds no widget layer of its own: views use ordinary iced widgets,
/// whether through this module or a direct `iced` dependency.
pub mod widget {
    pub use iced_widget::*;
}

/// The element type produced by Sundae views: an ordinary iced element with
/// iced's default theme and renderer.
pub type Element<'a, Message, Renderer = iced_widget::Renderer> =
    iced_widget::core::Element<'a, Message, iced_widget::Theme, Renderer>;

/// An owned element with no borrow lifetime.
///
/// Views return this by default so they do not need lifetime parameters.
/// Borrowed [`Element`] values remain available when a view deliberately
/// borrows state or shared data for one render.
pub type View<Message, Renderer = iced_widget::Renderer> = Element<'static, Message, Renderer>;

/// Conversion accepted for the output of generated page and layout `view` calls.
///
/// This exists so a wrong `view` return type produces a targeted diagnostic
/// instead of an obscure iterator error. Application code normally returns a
/// [`View`] or borrowed [`Element`] directly and never names this trait.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `view` output for a page or layout",
    note = "`view` should return `sundae::View<Message>` (owned, no lifetime annotations) or borrowed `sundae::Element<'_, Message>`; build elements from iced widgets (for example `sundae::widget::text`) and finish with `.into()`"
)]
pub trait ViewOutput<Message> {
    /// Reborrow this output as an element with any shorter lifetime.
    fn into_view_output<'a>(self) -> Element<'a, Message>
    where
        Self: 'a;
}

impl<'view, Message> ViewOutput<Message> for Element<'view, Message> {
    fn into_view_output<'out>(self) -> Element<'out, Message>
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
    pub use sundae_core::{
        AppContext, AppHandle, AppMessageOf, AppRoute, AppSpec, Capture, CommandEnv, CommandParts,
        Extractor, GuardHandler, InstanceKey, Layout, LayoutInit, LayoutLookup, LayoutOwner,
        LayoutSubscriptions, LayoutUpdate, LayoutView, NodeId, Page, PageInit, PageSubscriptions,
        PageUpdate, PageView, RootDispatch, RouteChain, RouteTable, RoutedMessage, Runtime,
        UpstreamFromLayout, UpstreamParts, call_guard, layout_init, layout_subscriptions,
        layout_update, layout_view, page_init, page_subscriptions, page_update, page_view,
        parse_capture,
    };
    pub use sundae_routing::{MatchError, PathTail, Pattern, Router};
}
