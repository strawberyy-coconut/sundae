//! Generic generated-app runtime.
//!
//! `routes!` emits the closed route, message, and state enums for one route
//! table, plus a small [`AppSpec`] adapter that describes how those types
//! initialize, update, view, and subscribe to their owners. This module owns
//! the state machine that drives them: route matching and guards, mounting
//! and transitions, history resolution, turn ordering, and upstream draining.

use std::ops::{Deref, DerefMut};

use iced_futures::{MaybeSend, Subscription};
use iced_runtime::Task;
use sundae_routing::{MatchError, PathTail, normalize_path, split_target};

use crate::extract::{HasCaptures, HasPathTail, HasQuery, HasRouteInfo, HasShared, RouteInfo};
use crate::runtime::{
    HostedApp, InitNavigationLimitExceeded, RuntimeApp, TurnEffects, run_turn, settle_init_effects,
};
use crate::{
    Cmd, Guard, GuardResolution, HasLayout, History, HistoryAction, HistoryEvent, InstanceId,
    InstanceIdAllocator, InstanceSet, LayoutOwner, Nav, NavTarget, RouteChain, UpstreamTarget,
    plan_transition, resolve_guards,
};

/// Outcome of resolving one candidate route through guards.
struct RouteResolution {
    /// The route mounted (or the navigation was denied to not-found).
    allowed: bool,
    /// At least one guard redirect changed the entered target.
    redirected: bool,
}

/// A generated route value with the metadata the runtime needs.
pub trait AppRoute: Clone + PartialEq + 'static {
    /// The reverse-routed path of this route.
    fn path(&self) -> String;

    /// The layout and page identity chain of this route.
    fn chain(&self) -> RouteChain;

    /// Ordered guard paths attached to this route, outermost first.
    fn guards(&self) -> &'static [&'static str];

    /// Ordered capture values used by `Path<T>` extraction.
    fn capture_values(&self) -> Vec<String>;

    /// The wildcard tail, when this route has one.
    fn path_tail(&self) -> Option<PathTail>;
}

/// A generated route table that decodes a target into a typed route.
pub trait RouteTable<R> {
    /// Resolve a target path, query, and fragment into a route.
    fn at(&self, target: &str) -> Result<R, MatchError>;
}

/// The app-level message envelope shared by generated runtimes.
///
/// `Ui` carries UI wrapper messages, `Page` and `Layout` address task results
/// to a live instance, and `Shared` carries root state-scope work.
pub enum RoutedMessage<R, P, L, D> {
    /// A message from the generated UI message wrappers.
    Ui(R),
    /// An instance-addressed page task result.
    Page {
        /// Target page instance.
        target: InstanceId,
        /// Page message payload.
        message: P,
    },
    /// An instance-addressed layout task result.
    Layout {
        /// Target layout instance.
        target: InstanceId,
        /// Layout message payload.
        message: L,
    },
    /// A root shared-state task result.
    Shared(D),
}

/// The concrete app message type for an [`AppSpec`].
#[doc(hidden)]
pub type AppMessageOf<S> = RoutedMessage<
    <S as AppSpec>::RootMessage,
    <S as AppSpec>::PageMessage,
    <S as AppSpec>::LayoutMessage,
    <S as AppSpec>::SharedMessage,
>;

/// Target selected by a generated root UI message.
pub enum RootDispatch<P, L> {
    /// The message belongs to the active page.
    Page(P),
    /// The message belongs to one mounted layout.
    Layout(L),
}

/// Parts of one generated upstream message.
pub enum UpstreamParts<L, D> {
    /// An ancestor layout message.
    Layout(L),
    /// A root shared-state message.
    Shared(D),
}

/// Read-only extractor context for a route resolution or lifecycle call.
pub struct AppContext<'a, S: AppSpec> {
    shared: &'a S::Shared,
    layouts: &'a [S::LayoutState],
    captures: Vec<String>,
    tail: Option<PathTail>,
    query: String,
    path: String,
    fragment: Option<String>,
}

impl<'a, S: AppSpec> AppContext<'a, S> {
    fn new(
        shared: &'a S::Shared,
        layouts: &'a [S::LayoutState],
        route: &S::Route,
        query: &str,
        fragment: Option<&str>,
    ) -> Self {
        Self {
            shared,
            layouts,
            captures: route.capture_values(),
            tail: route.path_tail(),
            query: query.to_owned(),
            path: route.path(),
            fragment: fragment.map(str::to_owned),
        }
    }

    /// Borrow the mounted layout states visible in this context.
    #[doc(hidden)]
    pub fn __layouts(&self) -> &'a [S::LayoutState] {
        self.layouts
    }
}

/// Per-layout lookup used by the core `HasLayout` blanket implementations.
///
/// The route macro implements this once per layout type; `AppContext`,
/// `Runtime`, and generated app handles then resolve `Scope<L>` extracts
/// through the same generated match.
#[doc(hidden)]
pub trait LayoutLookup<S: AppSpec>: LayoutOwner + Sized {
    /// Human-readable layout name for diagnostics.
    const OWNER_NAME: &'static str;

    /// Find this layout in the mounted layout chain.
    fn lookup(states: &[S::LayoutState]) -> Option<&Self>;
}

impl<S: AppSpec, L> HasLayout<L> for AppContext<'_, S>
where
    L: LayoutLookup<S>,
{
    fn layout(&self) -> &L {
        L::lookup(self.layouts)
            .unwrap_or_else(|| panic!("layout `{}` is not mounted in this context", L::OWNER_NAME))
    }
}

impl<S: AppSpec, L> HasLayout<L> for Runtime<S>
where
    L: LayoutLookup<S>,
{
    fn layout(&self) -> &L {
        L::lookup(&self.layouts)
            .unwrap_or_else(|| panic!("layout `{}` is not mounted in this context", L::OWNER_NAME))
    }
}

impl<T, L> HasLayout<L> for T
where
    T: AppHandle,
    L: LayoutLookup<T::Spec>,
{
    fn layout(&self) -> &L {
        L::lookup(self.__layouts())
            .unwrap_or_else(|| panic!("layout `{}` is not mounted in this context", L::OWNER_NAME))
    }
}

impl<S: AppSpec> HasShared for AppContext<'_, S> {
    type Shared = S::Shared;

    fn shared(&self) -> &Self::Shared {
        self.shared
    }
}

impl<S: AppSpec> HasCaptures for AppContext<'_, S> {
    fn capture_values(&self) -> &[String] {
        &self.captures
    }
}

impl<S: AppSpec> HasQuery for AppContext<'_, S> {
    fn query_string(&self) -> &str {
        &self.query
    }
}

impl<S: AppSpec> HasPathTail for AppContext<'_, S> {
    fn path_tail(&self) -> &PathTail {
        self.tail
            .as_ref()
            .expect("wildcard tail is present for this route")
    }
}

impl<S: AppSpec> HasRouteInfo for AppContext<'_, S> {
    fn route_info(&self) -> RouteInfo<'_> {
        RouteInfo {
            path: &self.path,
            query: (!self.query.is_empty()).then_some(self.query.as_str()),
            fragment: self.fragment.as_deref(),
        }
    }
}

/// The app-specific adapter generated for one route table.
#[allow(clippy::type_complexity)]
pub trait AppSpec: Sized + 'static {
    /// Application-composed root shared state.
    type Shared: Default + 'static;
    /// The generated typed route value.
    type Route: AppRoute;
    /// The generated route table.
    type Routes: RouteTable<Self::Route> + 'static;
    /// The generated layout state container.
    type LayoutState: 'static;
    /// The generated page state container.
    type PageState: 'static;
    /// The generated root UI message enum.
    type RootMessage: MaybeSend + 'static;
    /// The generated page-owned message wrapper enum.
    type PageMessage: MaybeSend + 'static;
    /// The generated layout-owned message wrapper enum.
    type LayoutMessage: MaybeSend + 'static;
    /// The root state scope's own message enum.
    type SharedMessage: MaybeSend + 'static;
    /// The generated app-level upstream enum.
    type Upstream: UpstreamTarget + 'static;
    /// The rendered view type for the current mount.
    type View<'a>
    where
        Self: 'a;

    /// Owner names, innermost first, used in diagnostics.
    const OWNER_CHAIN: &'static [&'static str];

    /// Build the generated route matcher.
    fn new_routes() -> Self::Routes;

    /// Split one root UI message into its targeted owner payload.
    fn split_root(
        message: Self::RootMessage,
    ) -> RootDispatch<Self::PageMessage, Self::LayoutMessage>;

    /// Split one upstream message into a layout or root-state payload.
    fn split_upstream(
        upstream: Self::Upstream,
    ) -> UpstreamParts<Self::LayoutMessage, Self::SharedMessage>;

    /// Evaluate the guards attached to `route`.
    fn evaluate_guard(route: &Self::Route, context: &AppContext<'_, Self>) -> Guard<Self::Route>;

    /// Initialize one layout node.
    fn init_layout(
        node_id: u32,
        context: &AppContext<'_, Self>,
    ) -> (
        Self::LayoutState,
        Cmd<Self::LayoutMessage, Self::Upstream, Self::Route>,
    );

    /// Initialize the page selected by `route`.
    fn init_page(
        route: &Self::Route,
        context: &AppContext<'_, Self>,
    ) -> (
        Self::PageState,
        Cmd<Self::PageMessage, Self::Upstream, Self::Route>,
    );

    /// Update the mounted page with one page message, returning the page's
    /// owner name for conflict diagnostics and its command, if any.
    fn update_page(
        state: &mut Self::PageState,
        message: Self::PageMessage,
        context: &AppContext<'_, Self>,
    ) -> (
        &'static str,
        Option<Cmd<Self::PageMessage, Self::Upstream, Self::Route>>,
    );

    /// Locate the mounted layout targeted by `message`.
    fn layout_index_for_message(
        layouts: &[Self::LayoutState],
        message: &Self::LayoutMessage,
    ) -> Option<usize>;

    /// Update one mounted layout with one layout message, returning the
    /// layout's owner name for conflict diagnostics and its command, if any.
    fn update_layout(
        state: &mut Self::LayoutState,
        message: Self::LayoutMessage,
        context: &AppContext<'_, Self>,
    ) -> (
        &'static str,
        Option<Cmd<Self::LayoutMessage, Self::Upstream, Self::Route>>,
    );

    /// Update the root shared state scope and return its owner name.
    fn update_shared(
        shared: &mut Self::Shared,
        message: Self::SharedMessage,
    ) -> (
        &'static str,
        Cmd<Self::SharedMessage, Self::Upstream, Self::Route>,
    );

    /// Build the active page's subscription.
    fn subscribe_page(
        state: &Self::PageState,
        context: &AppContext<'_, Self>,
    ) -> Subscription<Self::PageMessage>;

    /// Build one mounted layout's subscription.
    fn subscribe_layout(
        state: &Self::LayoutState,
        context: &AppContext<'_, Self>,
    ) -> Subscription<Self::LayoutMessage>;

    /// Build the persistent root shared-state subscriptions.
    fn subscribe_shared(shared: &Self::Shared) -> Subscription<Self::SharedMessage>;

    /// Render the active page and layout chain.
    fn view<'a>(runtime: &'a Runtime<Self>) -> Option<Self::View<'a>>
    where
        Self: 'a;
}

/// The generic headless application runtime for one generated [`AppSpec`].
pub struct Runtime<S: AppSpec> {
    /// Application-composed shared state.
    pub shared: S::Shared,
    layouts: Vec<S::LayoutState>,
    page: Option<S::PageState>,
    instances: InstanceSet,
    allocator: InstanceIdAllocator,
    route: Option<S::Route>,
    query: String,
    fragment: Option<String>,
    captures: Vec<String>,
    path: String,
    tail: Option<PathTail>,
    routes: S::Routes,
    guard_loop: Option<Vec<S::Route>>,
    pending_tasks: Vec<Task<AppMessageOf<S>>>,
    pending_init: Vec<Cmd<AppMessageOf<S>, S::Upstream, S::Route>>,
    pending_history: Option<HistoryAction>,
}

impl<S: AppSpec> Runtime<S> {
    /// Create an empty app with the route router and shared state.
    pub fn new(shared: S::Shared) -> Self {
        Self {
            shared,
            layouts: Vec::new(),
            page: None,
            instances: InstanceSet::new(),
            allocator: InstanceIdAllocator::new(),
            route: None,
            query: String::new(),
            fragment: None,
            captures: Vec::new(),
            path: String::new(),
            tail: None,
            routes: S::new_routes(),
            guard_loop: None,
            pending_tasks: Vec::new(),
            pending_init: Vec::new(),
            pending_history: None,
        }
    }

    /// The current typed route, if a page is mounted.
    pub fn route(&self) -> Option<&S::Route> {
        self.route.as_ref()
    }

    /// The active page instance id, if any.
    pub fn page_id(&self) -> Option<InstanceId> {
        self.instances.page().map(|page| page.id())
    }

    /// Active layout instance ids from outermost to innermost.
    pub fn layout_ids(&self) -> Vec<InstanceId> {
        self.instances
            .layouts()
            .iter()
            .map(|layout| layout.id())
            .collect()
    }

    /// The redirect chain of the last navigation that exceeded the guard limit.
    pub fn guard_loop(&self) -> Option<&[S::Route]> {
        self.guard_loop.as_deref()
    }

    /// Drain tasks produced by page/layout `init` during navigation.
    pub fn take_pending_tasks(&mut self) -> Task<AppMessageOf<S>> {
        let pending = std::mem::take(&mut self.pending_tasks);
        if pending.is_empty() {
            Task::none()
        } else {
            Task::batch(pending)
        }
    }

    /// The current resolved location including preserved query and fragment.
    pub fn location(&self) -> Option<String> {
        self.route
            .as_ref()
            .map(|_| format_location(&self.path, &self.query, self.fragment.as_deref()))
    }

    /// The history operation resolved by the last update, not yet flushed.
    pub fn pending_history_action(&self) -> Option<&HistoryAction> {
        self.pending_history.as_ref()
    }

    /// Take the history operation resolved by the last update, if any.
    pub fn take_history_action(&mut self) -> Option<HistoryAction> {
        self.pending_history.take()
    }

    /// Apply any pending resolved history operation to `history`.
    pub fn flush_history(&mut self, history: &mut impl History) {
        if let Some(action) = self.pending_history.take() {
            apply_history(history, action);
        }
    }

    /// Resolve a location path (with optional query/fragment), guards, and
    /// mount state. This is the path for startup and external history events:
    /// the history already points at `target`, so no history operation is
    /// recorded for an allowed route.
    ///
    /// When a guard redirects to a different target (route, query, or
    /// fragment), the history no longer matches the mounted location; `visit`
    /// then records [`HistoryAction::Replace`] with the resolved location so
    /// the host can flush it (see `HostedApp::visit_and_flush`). Init-driven
    /// navigation resolved while mounting is also reported through
    /// [`Self::pending_history_action`].
    pub fn visit(&mut self, target: &str) -> Result<(), MatchError> {
        self.pending_history = None;
        let split = split_target(target);
        match self.routes.at(target) {
            Ok(route) => {
                let query = split.query.unwrap_or("").to_owned();
                let fragment = split.fragment.map(str::to_owned);
                let outcome = self.resolve_route(route, query, fragment);
                if outcome.allowed
                    && outcome.redirected
                    && let Some(location) = self.location()
                {
                    self.pending_history = Some(HistoryAction::Replace(location));
                }
                let init_task = self.settle_pending_init();
                if init_task.units() > 0 {
                    self.pending_tasks.push(init_task);
                }
                Ok(())
            }
            Err(error) => {
                self.guard_loop = None;
                self.clear_not_found();
                Err(error)
            }
        }
    }

    /// Resolve an external history event location. Invalid paths and unmatched
    /// routes clear the app to not-found.
    pub fn handle_history_event(&mut self, event: &HistoryEvent) {
        let _ = self.visit(&event.location);
    }

    /// Activate a link target: resolve guards first, then push the final
    /// location or replace it when a guard redirected.
    pub fn navigate(&mut self, history: &mut impl History, target: &str) -> Result<(), MatchError> {
        self.pending_history = None;
        let split = split_target(target);
        let query = split.query.unwrap_or("").to_owned();
        let fragment = split.fragment.map(str::to_owned);
        match self.routes.at(target) {
            Ok(route) => {
                let initial_location = format_location(&route.path(), &query, fragment.as_deref());
                let outcome = self.resolve_route(route, query, fragment);
                let init_task = self.settle_pending_init();
                if init_task.units() > 0 {
                    self.pending_tasks.push(init_task);
                }
                let action = if let Some(init_action) = self.pending_history.take() {
                    init_action
                } else if outcome.allowed {
                    let location = self.location().expect("allowed navigation mounted a route");
                    if outcome.redirected {
                        HistoryAction::Replace(location)
                    } else {
                        HistoryAction::Push(location)
                    }
                } else {
                    HistoryAction::Push(initial_location)
                };
                apply_history(history, action);
                Ok(())
            }
            Err(error) => {
                self.guard_loop = None;
                self.clear_not_found();
                if let Ok(path) = normalize_path(split.path) {
                    let location =
                        format_location(&path, split.query.unwrap_or(""), split.fragment);
                    apply_history(history, HistoryAction::Push(location));
                }
                Err(error)
            }
        }
    }

    /// Run one complete turn for a root message or addressed task result.
    pub fn update(
        &mut self,
        message: impl Into<AppMessageOf<S>>,
    ) -> Result<TurnEffects<AppMessageOf<S>>, InitNavigationLimitExceeded> {
        self.pending_history = None;
        let message: AppMessageOf<S> = message.into();
        let mut effects = run_turn(self, message)?;
        self.pending_history = effects.history_action().cloned();
        let pending = self.take_pending_tasks();
        if pending.units() > 0 {
            effects = effects.with_tasks(pending);
        }
        effects = effects.with_history_action(self.pending_history.clone());
        Ok(effects)
    }

    /// Run one complete turn and immediately apply its resolved history
    /// operation to `history`.
    pub fn update_with_history(
        &mut self,
        history: &mut impl History,
        message: impl Into<AppMessageOf<S>>,
    ) -> Result<TurnEffects<AppMessageOf<S>>, InitNavigationLimitExceeded> {
        let effects = self.update(message)?;
        self.flush_history(history);
        Ok(effects)
    }

    /// Render the active page and layout chain.
    pub fn view(&self) -> Option<S::View<'_>> {
        S::view(self)
    }

    /// Borrow the active page state container.
    #[doc(hidden)]
    pub fn __page(&self) -> Option<&S::PageState> {
        self.page.as_ref()
    }

    /// Borrow the active layout state containers from outermost to innermost.
    #[doc(hidden)]
    pub fn __layouts(&self) -> &[S::LayoutState] {
        &self.layouts
    }

    fn settle_pending_init(&mut self) -> Task<AppMessageOf<S>> {
        let mut tasks: Vec<Task<AppMessageOf<S>>> = Vec::new();
        if let Ok(Some(action)) = settle_init_effects(self, &mut tasks) {
            self.pending_history = Some(action);
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    fn evaluate_guards(
        &self,
        candidate: &S::Route,
        query: &str,
        fragment: Option<&str>,
    ) -> Guard<S::Route> {
        let context = AppContext::new(&self.shared, &self.layouts, candidate, query, fragment);
        S::evaluate_guard(candidate, &context)
    }

    fn resolve_route(
        &mut self,
        initial: S::Route,
        query: String,
        fragment: Option<String>,
    ) -> RouteResolution {
        let initial_route = initial.clone();
        let mut entered_target = NavTarget::new(initial);
        if !query.is_empty() {
            entered_target = entered_target.with_query(query);
        }
        if let Some(fragment) = &fragment {
            entered_target = entered_target.with_fragment(fragment.clone());
        }
        let entered_query = entered_target.query_string().unwrap_or("").to_owned();
        let entered_fragment = entered_target.fragment().map(str::to_owned);

        let resolution = {
            let app = &*self;
            resolve_guards(entered_target, |candidate, query, fragment| {
                app.evaluate_guards(candidate, query, fragment)
            })
        };
        self.guard_loop = None;
        match resolution {
            Ok(GuardResolution::Allowed(target)) => {
                let final_query = target.query_string().unwrap_or("").to_owned();
                let final_fragment = target.fragment().map(str::to_owned);
                let redirected = target.route() != &initial_route
                    || final_query != entered_query
                    || final_fragment != entered_fragment;
                self.commit(target.route().clone(), final_query, final_fragment);
                RouteResolution {
                    allowed: true,
                    redirected,
                }
            }
            Ok(GuardResolution::NotFound) => {
                self.clear_not_found();
                RouteResolution {
                    allowed: false,
                    redirected: false,
                }
            }
            Err(error) => {
                self.guard_loop = Some(error.chain().to_vec());
                self.clear_not_found();
                RouteResolution {
                    allowed: false,
                    redirected: false,
                }
            }
        }
    }

    fn navigate_command(
        &mut self,
        route: S::Route,
        query: String,
        fragment: Option<String>,
        push: bool,
    ) -> Option<HistoryAction> {
        let initial_location = format_location(&route.path(), &query, fragment.as_deref());
        let outcome = self.resolve_route(route, query, fragment);
        let location = if outcome.allowed {
            self.location().expect("allowed route mounted")
        } else {
            initial_location
        };
        let action = if push && (!outcome.allowed || !outcome.redirected) {
            HistoryAction::Push(location)
        } else {
            HistoryAction::Replace(location)
        };
        Some(action)
    }

    fn clear_not_found(&mut self) {
        self.route = None;
        self.query.clear();
        self.fragment = None;
        self.captures.clear();
        self.path.clear();
        self.tail = None;
        self.pending_init.clear();
        self.page = None;
        self.layouts.clear();
        self.instances = InstanceSet::new();
    }

    fn commit(&mut self, route: S::Route, query: String, fragment: Option<String>) {
        let target_chain = route.chain();
        let plan = plan_transition(self.instances.chain().as_ref(), &target_chain);
        if plan.unmount_page() {
            self.page = None;
        }
        let keep = plan.kept_layouts();
        self.layouts.truncate(keep);
        self.route = Some(route.clone());
        self.query = query.clone();
        self.fragment = fragment.clone();
        self.captures = route.capture_values();
        self.path = route.path();
        self.tail = route.path_tail();
        self.instances.apply(&target_chain, &mut self.allocator);

        for key in &target_chain.layouts()[keep..] {
            let layout_index = self.layouts.len();
            let layout_instance_id = self
                .instances
                .layouts()
                .get(layout_index)
                .expect("transition mounted layout instance")
                .id();
            let (state, command) = {
                let context = AppContext::new(
                    &self.shared,
                    &self.layouts,
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                S::init_layout(key.node().index(), &context)
            };
            self.layouts.push(state);
            self.pending_init
                .push(address_layout::<S>(layout_instance_id, command));
        }

        if self.page.is_none() {
            let page_instance_id = self
                .instances
                .page()
                .expect("transition mounted page instance")
                .id();
            let (page_state, page_command) = {
                let context = AppContext::new(
                    &self.shared,
                    &self.layouts,
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                S::init_page(&route, &context)
            };
            self.page = Some(page_state);
            self.pending_init
                .push(address_page::<S>(page_instance_id, page_command));
        }
    }

    #[allow(clippy::type_complexity)]
    fn dispatch_message(
        &mut self,
        message: AppMessageOf<S>,
    ) -> (&'static str, Cmd<AppMessageOf<S>, S::Upstream, S::Route>) {
        match message {
            RoutedMessage::Ui(root) => match S::split_root(root) {
                RootDispatch::Page(message) => self.dispatch_page_message(message),
                RootDispatch::Layout(message) => self.dispatch_layout_message(message),
            },
            RoutedMessage::Page { target, message } => {
                if self.instances.page().map(|page| page.id()) == Some(target) {
                    self.dispatch_page_message(message)
                } else {
                    ("page", Cmd::none())
                }
            }
            RoutedMessage::Layout { target, message } => {
                if self
                    .instances
                    .layouts()
                    .iter()
                    .any(|layout| layout.id() == target)
                {
                    self.dispatch_layout_message(message)
                } else {
                    ("layout", Cmd::none())
                }
            }
            RoutedMessage::Shared(message) => {
                let (owner, command) = S::update_shared(&mut self.shared, message);
                (owner, address_shared::<S>(command))
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn dispatch_page_message(
        &mut self,
        message: S::PageMessage,
    ) -> (&'static str, Cmd<AppMessageOf<S>, S::Upstream, S::Route>) {
        let Some(route) = self.route.clone() else {
            return ("page", Cmd::none());
        };
        let Some(page_id) = self.instances.page().map(|page| page.id()) else {
            return ("page", Cmd::none());
        };
        let Runtime {
            shared,
            layouts,
            page,
            query,
            fragment,
            ..
        } = self;
        let Some(page) = page.as_mut() else {
            return ("page", Cmd::none());
        };
        let context = AppContext::new(shared, layouts, &route, query.as_str(), fragment.as_deref());
        let (owner, command) = S::update_page(page, message, &context);
        (
            owner,
            command
                .map(|command| address_page::<S>(page_id, command))
                .unwrap_or_else(Cmd::none),
        )
    }

    #[allow(clippy::type_complexity)]
    fn dispatch_layout_message(
        &mut self,
        message: S::LayoutMessage,
    ) -> (&'static str, Cmd<AppMessageOf<S>, S::Upstream, S::Route>) {
        let Some(route) = self.route.clone() else {
            return ("layout", Cmd::none());
        };
        let Some(index) = S::layout_index_for_message(&self.layouts, &message) else {
            return ("layout", Cmd::none());
        };
        let layout_id = self
            .instances
            .layouts()
            .get(index)
            .expect("mounted layout instance")
            .id();
        let Runtime {
            shared,
            layouts,
            query,
            fragment,
            ..
        } = self;
        let (before, rest) = layouts.split_at_mut(index);
        let (target, _) = rest.split_first_mut().expect("index is in bounds");
        let context = AppContext::new(shared, before, &route, query.as_str(), fragment.as_deref());
        let (owner, command) = S::update_layout(target, message, &context);
        (
            owner,
            command
                .map(|command| address_layout::<S>(layout_id, command))
                .unwrap_or_else(Cmd::none),
        )
    }

    fn collect_subscriptions(&self) -> Subscription<AppMessageOf<S>> {
        let mut subscriptions: Vec<Subscription<AppMessageOf<S>>> = Vec::new();
        if let (Some(route), Some(page)) = (self.route.as_ref(), self.page.as_ref()) {
            let context = AppContext::new(
                &self.shared,
                &self.layouts,
                route,
                &self.query,
                self.fragment.as_deref(),
            );
            let page_id = self.instances.page().expect("mounted page instance").id();
            subscriptions.push(address_page_subscription::<S>(
                page_id,
                S::subscribe_page(page, &context),
            ));
            for (index, layout) in self.layouts.iter().enumerate() {
                let layout_id = self.instances.layouts()[index].id();
                subscriptions.push(address_layout_subscription::<S>(
                    layout_id,
                    S::subscribe_layout(layout, &context),
                ));
            }
        }
        subscriptions.push(address_shared_subscription::<S>(S::subscribe_shared(
            &self.shared,
        )));
        Subscription::batch(subscriptions)
    }
}

fn address_page<S: AppSpec>(
    target: InstanceId,
    command: Cmd<S::PageMessage, S::Upstream, S::Route>,
) -> Cmd<AppMessageOf<S>, S::Upstream, S::Route> {
    command.map_message(move |message| RoutedMessage::Page { target, message })
}

fn address_layout<S: AppSpec>(
    target: InstanceId,
    command: Cmd<S::LayoutMessage, S::Upstream, S::Route>,
) -> Cmd<AppMessageOf<S>, S::Upstream, S::Route> {
    command.map_message(move |message| RoutedMessage::Layout { target, message })
}

fn address_shared<S: AppSpec>(
    command: Cmd<S::SharedMessage, S::Upstream, S::Route>,
) -> Cmd<AppMessageOf<S>, S::Upstream, S::Route> {
    command.map_message(RoutedMessage::Shared)
}

fn address_page_subscription<S: AppSpec>(
    target: InstanceId,
    subscription: Subscription<S::PageMessage>,
) -> Subscription<AppMessageOf<S>> {
    subscription
        .with(target)
        .map(|(target, message)| RoutedMessage::Page { target, message })
}

fn address_layout_subscription<S: AppSpec>(
    target: InstanceId,
    subscription: Subscription<S::LayoutMessage>,
) -> Subscription<AppMessageOf<S>> {
    subscription
        .with(target)
        .map(|(target, message)| RoutedMessage::Layout { target, message })
}

fn address_shared_subscription<S: AppSpec>(
    subscription: Subscription<S::SharedMessage>,
) -> Subscription<AppMessageOf<S>> {
    subscription.map(RoutedMessage::Shared)
}

impl<S: AppSpec> HasShared for Runtime<S> {
    type Shared = S::Shared;

    fn shared(&self) -> &Self::Shared {
        &self.shared
    }
}

impl<S: AppSpec> HasCaptures for Runtime<S> {
    fn capture_values(&self) -> &[String] {
        &self.captures
    }
}

impl<S: AppSpec> HasQuery for Runtime<S> {
    fn query_string(&self) -> &str {
        &self.query
    }
}

impl<S: AppSpec> HasPathTail for Runtime<S> {
    fn path_tail(&self) -> &PathTail {
        self.tail
            .as_ref()
            .expect("wildcard tail is present for this route")
    }
}

impl<S: AppSpec> HasRouteInfo for Runtime<S> {
    fn route_info(&self) -> RouteInfo<'_> {
        RouteInfo {
            path: &self.path,
            query: (!self.query.is_empty()).then_some(self.query.as_str()),
            fragment: self.fragment.as_deref(),
        }
    }
}

impl<S: AppSpec> RuntimeApp for Runtime<S> {
    type Route = S::Route;
    type Upstream = S::Upstream;
    type Message = AppMessageOf<S>;

    fn owner_chain(&self) -> Vec<String> {
        S::OWNER_CHAIN
            .iter()
            .map(|owner| (*owner).to_owned())
            .collect()
    }

    fn update(
        &mut self,
        message: AppMessageOf<S>,
    ) -> (&'static str, Cmd<AppMessageOf<S>, S::Upstream, S::Route>) {
        self.dispatch_message(message)
    }

    fn deliver_upstream(
        &mut self,
        upstream: S::Upstream,
    ) -> Cmd<AppMessageOf<S>, S::Upstream, S::Route> {
        match S::split_upstream(upstream) {
            UpstreamParts::Layout(message) => self.dispatch_layout_message(message).1,
            UpstreamParts::Shared(message) => {
                let (_, command) = S::update_shared(&mut self.shared, message);
                address_shared::<S>(command)
            }
        }
    }

    fn take_init_commands(&mut self) -> Vec<Cmd<AppMessageOf<S>, S::Upstream, S::Route>> {
        std::mem::take(&mut self.pending_init)
    }

    fn subscriptions(&self) -> Subscription<AppMessageOf<S>> {
        self.collect_subscriptions()
    }

    fn resolve_navigation(&mut self, navigation: Nav<S::Route>) -> Option<HistoryAction> {
        match navigation {
            Nav::Push(route) => {
                let query = self.query.clone();
                let fragment = self.fragment.clone();
                self.navigate_command(route, query, fragment, true)
            }
            Nav::Replace(route) => {
                let query = self.query.clone();
                let fragment = self.fragment.clone();
                self.navigate_command(route, query, fragment, false)
            }
            Nav::PushTo(target) => {
                let route = target.route().clone();
                let query = target.query_string().unwrap_or("").to_owned();
                let fragment = target.fragment().map(str::to_owned);
                self.navigate_command(route, query, fragment, true)
            }
            Nav::ReplaceTo(target) => {
                let route = target.route().clone();
                let query = target.query_string().unwrap_or("").to_owned();
                let fragment = target.fragment().map(str::to_owned);
                self.navigate_command(route, query, fragment, false)
            }
            Nav::Back => Some(HistoryAction::Back),
            Nav::Forward => Some(HistoryAction::Forward),
        }
    }
}

impl<S: AppSpec> HostedApp for Runtime<S> {
    type View<'a>
        = S::View<'a>
    where
        Self: 'a;

    fn create() -> Self {
        Self::new(<S::Shared as Default>::default())
    }

    fn visit(&mut self, location: &str) {
        let _ = Runtime::visit(self, location);
    }

    fn location(&self) -> Option<String> {
        Runtime::location(self)
    }

    fn take_pending_tasks(&mut self) -> Task<AppMessageOf<S>> {
        Runtime::take_pending_tasks(self)
    }

    fn handle_history_event(&mut self, event: &HistoryEvent) {
        Runtime::handle_history_event(self, event);
    }

    fn update_with_effects(
        &mut self,
        message: AppMessageOf<S>,
    ) -> Result<TurnEffects<AppMessageOf<S>>, InitNavigationLimitExceeded> {
        Runtime::update(self, message)
    }

    fn flush_history(&mut self, history: &mut impl History) {
        Runtime::flush_history(self, history);
    }

    fn view(&self) -> Option<S::View<'_>> {
        Runtime::view(self)
    }
}

/// Implemented by a generated app handle that derefs to its [`Runtime`].
///
/// Core provides the `RuntimeApp`, `HostedApp`, and extractor traits for the
/// generated handle so each route table does not repeat forwarding impls.
#[doc(hidden)]
pub trait AppHandle: Sized + DerefMut + Deref<Target = Runtime<Self::Spec>> + 'static {
    /// The generated app spec wrapped by this handle.
    type Spec: AppSpec;

    /// Wrap a runtime value in the handle.
    fn wrap(inner: Runtime<Self::Spec>) -> Self;
}

impl<T: AppHandle> HasShared for T {
    type Shared = <<T as AppHandle>::Spec as AppSpec>::Shared;

    fn shared(&self) -> &Self::Shared {
        <Runtime<T::Spec> as HasShared>::shared(&**self)
    }
}

impl<T: AppHandle> HasCaptures for T {
    fn capture_values(&self) -> &[String] {
        <Runtime<T::Spec> as HasCaptures>::capture_values(&**self)
    }
}

impl<T: AppHandle> HasQuery for T {
    fn query_string(&self) -> &str {
        <Runtime<T::Spec> as HasQuery>::query_string(&**self)
    }
}

impl<T: AppHandle> HasPathTail for T {
    fn path_tail(&self) -> &PathTail {
        <Runtime<T::Spec> as HasPathTail>::path_tail(&**self)
    }
}

impl<T: AppHandle> HasRouteInfo for T {
    fn route_info(&self) -> RouteInfo<'_> {
        <Runtime<T::Spec> as HasRouteInfo>::route_info(&**self)
    }
}

impl<T: AppHandle> RuntimeApp for T {
    type Route = <T::Spec as AppSpec>::Route;
    type Upstream = <T::Spec as AppSpec>::Upstream;
    type Message = AppMessageOf<T::Spec>;

    fn owner_chain(&self) -> Vec<String> {
        <Runtime<T::Spec> as RuntimeApp>::owner_chain(&**self)
    }

    fn update(
        &mut self,
        message: Self::Message,
    ) -> (
        &'static str,
        Cmd<Self::Message, Self::Upstream, Self::Route>,
    ) {
        <Runtime<T::Spec> as RuntimeApp>::update(&mut **self, message)
    }

    fn deliver_upstream(
        &mut self,
        upstream: Self::Upstream,
    ) -> Cmd<Self::Message, Self::Upstream, Self::Route> {
        <Runtime<T::Spec> as RuntimeApp>::deliver_upstream(&mut **self, upstream)
    }

    fn take_init_commands(&mut self) -> Vec<Cmd<Self::Message, Self::Upstream, Self::Route>> {
        <Runtime<T::Spec> as RuntimeApp>::take_init_commands(&mut **self)
    }

    fn subscriptions(&self) -> Subscription<Self::Message> {
        <Runtime<T::Spec> as RuntimeApp>::subscriptions(&**self)
    }

    fn resolve_navigation(&mut self, navigation: Nav<Self::Route>) -> Option<HistoryAction> {
        <Runtime<T::Spec> as RuntimeApp>::resolve_navigation(&mut **self, navigation)
    }
}

impl<T: AppHandle> HostedApp for T {
    type View<'a>
        = <T::Spec as AppSpec>::View<'a>
    where
        Self: 'a;

    fn create() -> Self {
        Self::wrap(Runtime::new(
            <<T::Spec as AppSpec>::Shared as Default>::default(),
        ))
    }

    fn visit(&mut self, location: &str) {
        let _ = Runtime::visit(&mut **self, location);
    }

    fn location(&self) -> Option<String> {
        Runtime::location(&**self)
    }

    fn take_pending_tasks(&mut self) -> Task<Self::Message> {
        Runtime::take_pending_tasks(&mut **self)
    }

    fn handle_history_event(&mut self, event: &HistoryEvent) {
        Runtime::handle_history_event(&mut **self, event);
    }

    fn update_with_effects(
        &mut self,
        message: Self::Message,
    ) -> Result<TurnEffects<Self::Message>, InitNavigationLimitExceeded> {
        Runtime::update(&mut **self, message)
    }

    fn flush_history(&mut self, history: &mut impl History) {
        Runtime::flush_history(&mut **self, history);
    }

    fn view(&self) -> Option<Self::View<'_>> {
        Runtime::view(&**self)
    }
}

fn format_location(path: &str, query: &str, fragment: Option<&str>) -> String {
    let mut location = path.to_owned();
    if !query.is_empty() {
        location.push('?');
        location.push_str(query);
    }
    if let Some(fragment) = fragment {
        location.push('#');
        location.push_str(fragment);
    }
    location
}

fn apply_history<D: History>(history: &mut D, action: HistoryAction) {
    match action {
        HistoryAction::Push(location) => history.push(&location),
        HistoryAction::Replace(location) => history.replace(&location),
        HistoryAction::Back => history.back(),
        HistoryAction::Forward => history.forward(),
    }
}
