//! Sundae's logical application model.
//!
//! This crate owns target-independent application structure: route-tree
//! identity, the active instance chain, transition planning, stale delivery
//! rejection, commands and their ordering, the history [`History`] boundary,
//! and the iced task and subscription types commands carry. It knows nothing
//! about Cargo, filesystem output, dev servers, renderers, or platform I/O.
//!
//! Implemented milestones:
//!
//! - Milestone 1: [`RouteTree`], [`InstanceSet`], [`RouteChain`],
//!   [`plan_transition`], and [`History`].
//! - Milestone 2: [`Cmd`], [`Nav`], [`NavAccumulator`],
//!   [`drain_upstream`], [`run_turn`], and [`RuntimeApp`].

#![forbid(unsafe_code)]

mod app;
mod capture;
mod chain;
mod cmd;
mod contract;
mod extract;
mod guards;
mod handlers;
mod history;
mod identity;
mod instances;
mod runtime;
mod tree;

#[doc(hidden)]
pub use app::{
    AppContext, AppHandle, AppMessageOf, AppRoute, AppSpec, LayoutLookup, RootDispatch, RouteTable,
    RoutedMessage, Runtime, UpstreamParts,
};
pub use capture::parse_capture;
pub use chain::{RouteChain, TransitionPlan, plan_transition};
pub use cmd::{
    Cmd, CommandParts, ConflictPolicy, Nav, NavAccumulator, NavConflict, NavTarget,
    UpstreamFromLayout, UpstreamTarget,
};
#[doc(hidden)]
pub use contract::{
    CommandEnv, Layout, LayoutInit, LayoutSubscriptions, LayoutUpdate, LayoutView, Page, PageInit,
    PageSubscriptions, PageUpdate, PageView, layout_init, layout_subscriptions, layout_update,
    layout_view, page_init, page_subscriptions, page_update, page_view,
};
pub use extract::{
    Extractor, FromRef, HasCaptures, HasLayout, HasPathTail, HasQuery, HasRouteInfo, HasShared,
    LayoutOwner, Path, Query, QueryError, RouteInfo, Scope,
};
pub use guards::{Guard, GuardResolution, MAX_GUARD_REDIRECTS, RedirectLoop, resolve_guards};
#[doc(hidden)]
pub use handlers::{
    GuardHandler, InitHandler, OutletViewHandler, SubscriptionHandler, UpdateHandler, ViewHandler,
    call_guard, call_init, call_outlet_view, call_subscriptions, call_update, call_view,
};
pub use history::{History, HistoryAction, HistoryEvent, MemoryHistory};
pub use identity::{Capture, InstanceId, InstanceIdAllocator, InstanceKey, NodeId};
pub use instances::{Delivery, InstanceSet, LiveInstance, TransitionOutcome};
pub use runtime::{
    HostedApp, InitNavigationLimitExceeded, MAX_INIT_NAVIGATION_HOPS, RuntimeApp, TurnEffects,
    drain_upstream, run_turn,
};
pub use tree::{NodeKind, RouteNode, RouteTree, TreeError};

pub use iced_futures::Subscription;
pub use iced_runtime::Task;
