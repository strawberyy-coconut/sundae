//! Generic generated-app runtime.
//!
//! `routes!` emits the closed route, message, and state enums for one route
//! table, plus a small [`AppSpec`] adapter that describes how those types
//! initialize, update, view, and subscribe to their owners. This module owns
//! the state machine that drives them: route matching and guards, mounting
//! and transitions, history resolution, turn ordering, and upstream waves.

use std::ops::{Deref, DerefMut};

use iced_futures::Subscription;
use iced_runtime::Task;
use sundae_routing::{MatchError, PathTail, normalize_path, split_target};

use crate::extract::{HasCaptures, HasPathTail, HasQuery, HasRouteInfo, HasShared, RouteInfo};
use crate::runtime::{
    HostedApp, MAX_UPSTREAM_WAVES, RuntimeApp, TurnEffects, WaveLimitExceeded,
    drain_upstream_waves, run_turn,
};
use crate::{
    Cmd, Driver, Guard, GuardResolution, HasLayout, HistoryAction, HistoryEvent, InstanceId,
    InstanceIdAllocator, InstanceSet, LayoutOwner, Nav, NavAccumulator, OwnerMessage, RouteChain,
    UpstreamTarget, plan_transition, resolve_guards,
};

/// A generated route value with the metadata the runtime needs.
pub trait AppRoute: Clone + PartialEq + 'static {
    /// The reverse-routed path of this route.
    fn path(&self) -> String;

    /// The layout and page identity chain of this route.
    fn chain(&self) -> RouteChain;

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

/// Parts of one app-level message after the generated enum match.
pub enum AppMessageParts<R, P, L, D> {
    /// A message from the generated UI message wrappers.
    Root(R),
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
    /// A shared-domain task result.
    Domain(D),
}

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
    /// A shared-domain message.
    Domain(D),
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
        L::lookup(&self.__layouts())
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

/// Context passed to shared-domain lifecycle functions.
#[doc(hidden)]
pub struct DomainContext;

/// The app-specific adapter generated for one route table.
pub trait AppSpec: Sized + 'static {
    /// Application-composed shared state.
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
    type RootMessage;
    /// The generated page-owned message wrapper enum.
    type PageMessage;
    /// The generated layout-owned message wrapper enum.
    type LayoutMessage;
    /// The generated shared-domain message enum.
    type DomainMessage;
    /// The generated app-level upstream enum.
    type Upstream: UpstreamTarget + 'static;
    /// The generated app-level message enum.
    type Message: OwnerMessage<Route = Self::Route, Upstream = Self::Upstream>;
    /// The rendered view type for the current mount.
    type View<'a>
    where
        Self: 'a;

    /// Owner names, innermost first, used in diagnostics.
    const OWNER_CHAIN: &'static [&'static str];

    /// Build the generated route matcher.
    fn new_routes() -> Self::Routes;

    /// Split one app message into its generated payload.
    fn split_message(
        message: Self::Message,
    ) -> AppMessageParts<
        Self::RootMessage,
        Self::PageMessage,
        Self::LayoutMessage,
        Self::DomainMessage,
    >;

    /// Split one root UI message into its targeted owner payload.
    fn split_root(
        message: Self::RootMessage,
    ) -> RootDispatch<Self::PageMessage, Self::LayoutMessage>;

    /// Split one upstream message into a layout or domain payload.
    fn split_upstream(
        upstream: Self::Upstream,
    ) -> UpstreamParts<Self::LayoutMessage, Self::DomainMessage>;

    /// The owner that handles a root message, for conflict diagnostics.
    fn owner_of(message: &Self::Message) -> &'static str;

    /// Evaluate the guards attached to `route`.
    fn evaluate_guard(route: &Self::Route, context: &AppContext<'_, Self>) -> Guard<Self::Route>;

    /// Initialize one layout node.
    fn init_layout(
        node_id: u32,
        context: &AppContext<'_, Self>,
        instance_id: InstanceId,
    ) -> (Self::LayoutState, Cmd<Self::Message>);

    /// Initialize the page selected by `route`.
    fn init_page(
        route: &Self::Route,
        context: &AppContext<'_, Self>,
        instance_id: InstanceId,
    ) -> (Self::PageState, Cmd<Self::Message>);

    /// Update the mounted page with one page message.
    fn update_page(
        state: &mut Self::PageState,
        message: Self::PageMessage,
        context: &AppContext<'_, Self>,
        target: InstanceId,
    ) -> Option<Cmd<Self::Message>>;

    /// Locate the mounted layout targeted by `message`.
    fn layout_index_for_message(
        layouts: &[Self::LayoutState],
        message: &Self::LayoutMessage,
    ) -> Option<usize>;

    /// Update one mounted layout with one layout message.
    fn update_layout(
        state: &mut Self::LayoutState,
        message: Self::LayoutMessage,
        context: &AppContext<'_, Self>,
        target: InstanceId,
    ) -> Option<Cmd<Self::Message>>;

    /// Update one shared domain.
    fn update_domain(shared: &mut Self::Shared, message: Self::DomainMessage)
    -> Cmd<Self::Message>;

    /// Build the active page's subscription.
    fn subscribe_page(
        state: &Self::PageState,
        context: &AppContext<'_, Self>,
        instance_id: InstanceId,
    ) -> Subscription<Self::Message>;

    /// Build one mounted layout's subscription.
    fn subscribe_layout(
        state: &Self::LayoutState,
        context: &AppContext<'_, Self>,
        instance_id: InstanceId,
    ) -> Subscription<Self::Message>;

    /// Build the persistent shared-domain subscriptions.
    fn subscribe_domains(shared: &Self::Shared) -> Subscription<Self::Message>;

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
    pending_tasks: Vec<Task<S::Message>>,
    pending_init: Vec<Cmd<S::Message>>,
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
    pub fn take_pending_tasks(&mut self) -> Task<S::Message> {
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

    /// Apply any pending resolved history operation to `driver`.
    pub fn flush_history(&mut self, driver: &mut impl Driver) {
        if let Some(action) = self.pending_history.take() {
            apply_history(driver, action);
        }
    }

    /// Resolve a location path (with optional query/fragment), guards, and
    /// mount state. This is the path for startup and external history events:
    /// the driver already points at `target`, so no driver operation is
    /// recorded.
    pub fn visit(&mut self, target: &str) -> Result<(), MatchError> {
        self.pending_history = None;
        let split = split_target(target);
        match self.routes.at(target) {
            Ok(route) => {
                let query = split.query.unwrap_or("").to_owned();
                let fragment = split.fragment.map(str::to_owned);
                let _ = self.resolve_route(route, query, fragment);
                let init_task = self.flush_init_effects().unwrap_or_else(|_| Task::none());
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
    pub fn navigate(&mut self, driver: &mut impl Driver, target: &str) -> Result<(), MatchError> {
        self.pending_history = None;
        let split = split_target(target);
        let query = split.query.unwrap_or("").to_owned();
        let fragment = split.fragment.map(str::to_owned);
        match self.routes.at(target) {
            Ok(route) => {
                let initial_location = format_location(&route.path(), &query, fragment.as_deref());
                let initial_route = route.clone();
                let allowed = self.resolve_route(route, query, fragment);
                let init_task = self.flush_init_effects().unwrap_or_else(|_| Task::none());
                if init_task.units() > 0 {
                    self.pending_tasks.push(init_task);
                }
                let action = if let Some(init_action) = self.pending_history.take() {
                    init_action
                } else if allowed {
                    let location = self.location().expect("allowed navigation mounted a route");
                    if self.route.as_ref() == Some(&initial_route) {
                        HistoryAction::Push(location)
                    } else {
                        HistoryAction::Replace(location)
                    }
                } else {
                    HistoryAction::Push(initial_location)
                };
                apply_history(driver, action);
                Ok(())
            }
            Err(error) => {
                self.guard_loop = None;
                self.clear_not_found();
                if let Ok(path) = normalize_path(split.path) {
                    let location =
                        format_location(&path, split.query.unwrap_or(""), split.fragment);
                    apply_history(driver, HistoryAction::Push(location));
                }
                Err(error)
            }
        }
    }

    /// Run one complete turn for a root message or addressed task result.
    pub fn update(
        &mut self,
        message: impl Into<S::Message>,
    ) -> Result<TurnEffects<S::Message>, WaveLimitExceeded> {
        self.pending_history = None;
        let message: S::Message = message.into();
        let mut effects = run_turn(self, message)?;
        self.pending_history = effects.history_action().cloned();
        let init_task = self.flush_init_effects()?;
        if init_task.units() > 0 {
            effects = effects.with_tasks(init_task);
        }
        let pending = self.take_pending_tasks();
        if pending.units() > 0 {
            effects = effects.with_tasks(pending);
        }
        effects = effects.with_history_action(self.pending_history.clone());
        Ok(effects)
    }

    /// Run one complete turn and immediately apply its resolved history
    /// operation to `driver`.
    pub fn update_with_driver(
        &mut self,
        driver: &mut impl Driver,
        message: impl Into<S::Message>,
    ) -> Result<TurnEffects<S::Message>, WaveLimitExceeded> {
        let effects = self.update(message)?;
        self.flush_history(driver);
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

    fn flush_init_effects(&mut self) -> Result<Task<S::Message>, WaveLimitExceeded> {
        let mut tasks: Vec<Task<S::Message>> = Vec::new();
        let owners = <Self as RuntimeApp>::owner_chain(self);
        let owner_refs: Vec<&str> = owners.iter().map(String::as_str).collect();
        for _ in 0..MAX_UPSTREAM_WAVES {
            if self.pending_init.is_empty() {
                break;
            }
            let commands = std::mem::take(&mut self.pending_init);
            let mut upstream: Vec<S::Upstream> = Vec::new();
            let mut navigation = NavAccumulator::new();
            for command in commands {
                let (task, more_upstream, intent) = command.into_parts();
                if task.units() > 0 {
                    tasks.push(task);
                }
                upstream.extend(more_upstream);
                if let Some(intent) = intent {
                    navigation.record("init", intent);
                }
            }
            drain_upstream_waves(upstream, &owner_refs, |upstream| {
                let command = <Self as RuntimeApp>::deliver_upstream(self, upstream);
                let (task, more_upstream, intent) = command.into_parts();
                if task.units() > 0 {
                    tasks.push(task);
                }
                if let Some(intent) = intent {
                    navigation.record("upstream", intent);
                }
                more_upstream
            })?;
            if let Some(intent) = navigation.into_intent()
                && let Some(action) = <Self as RuntimeApp>::resolve_navigation(self, intent)
            {
                self.pending_history = Some(action);
            }
        }
        if tasks.is_empty() {
            Ok(Task::none())
        } else {
            Ok(Task::batch(tasks))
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
    ) -> bool {
        let resolution = {
            let app = &*self;
            resolve_guards(initial, |candidate| {
                app.evaluate_guards(candidate, &query, fragment.as_deref())
            })
        };
        self.guard_loop = None;
        match resolution {
            Ok(GuardResolution::Allowed(route)) => {
                self.commit(route, query, fragment);
                true
            }
            Ok(GuardResolution::NotFound) => {
                self.clear_not_found();
                false
            }
            Err(error) => {
                self.guard_loop = Some(error.chain().to_vec());
                self.clear_not_found();
                false
            }
        }
    }

    fn navigate_command(&mut self, route: S::Route, push: bool) -> Option<HistoryAction> {
        let query = self.query.clone();
        let fragment = self.fragment.clone();
        let initial_location = format_location(&route.path(), &query, fragment.as_deref());
        let initial_route = route.clone();
        let allowed = self.resolve_route(route, query, fragment);
        let location = if allowed {
            self.location().expect("allowed route mounted")
        } else {
            initial_location
        };
        let action = if push && (!allowed || self.route.as_ref() == Some(&initial_route)) {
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
                S::init_layout(key.node().index(), &context, layout_instance_id)
            };
            self.layouts.push(state);
            self.pending_init.push(command);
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
                S::init_page(&route, &context, page_instance_id)
            };
            self.page = Some(page_state);
            self.pending_init.push(page_command);
        }
    }

    fn dispatch_message(&mut self, message: S::Message) -> Cmd<S::Message> {
        match S::split_message(message) {
            AppMessageParts::Root(root) => match S::split_root(root) {
                RootDispatch::Page(message) => self.dispatch_page_message(message),
                RootDispatch::Layout(message) => self.dispatch_layout_message(message),
            },
            AppMessageParts::Page { target, message } => {
                if self.instances.page().map(|page| page.id()) == Some(target) {
                    self.dispatch_page_message(message)
                } else {
                    Cmd::none()
                }
            }
            AppMessageParts::Layout { target, message } => {
                if self
                    .instances
                    .layouts()
                    .iter()
                    .any(|layout| layout.id() == target)
                {
                    self.dispatch_layout_message(message)
                } else {
                    Cmd::none()
                }
            }
            AppMessageParts::Domain(message) => S::update_domain(&mut self.shared, message),
        }
    }

    fn dispatch_page_message(&mut self, message: S::PageMessage) -> Cmd<S::Message> {
        let Some(route) = self.route.clone() else {
            return Cmd::none();
        };
        let Some(page_id) = self.instances.page().map(|page| page.id()) else {
            return Cmd::none();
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
            return Cmd::none();
        };
        let context = AppContext::new(shared, layouts, &route, query.as_str(), fragment.as_deref());
        S::update_page(page, message, &context, page_id).unwrap_or_else(Cmd::none)
    }

    fn dispatch_layout_message(&mut self, message: S::LayoutMessage) -> Cmd<S::Message> {
        let Some(route) = self.route.clone() else {
            return Cmd::none();
        };
        let Some(index) = S::layout_index_for_message(&self.layouts, &message) else {
            return Cmd::none();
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
        S::update_layout(target, message, &context, layout_id).unwrap_or_else(Cmd::none)
    }

    fn collect_subscriptions(&self) -> Subscription<S::Message> {
        let mut subscriptions: Vec<Subscription<S::Message>> = Vec::new();
        if let (Some(route), Some(page)) = (self.route.as_ref(), self.page.as_ref()) {
            let context = AppContext::new(
                &self.shared,
                &self.layouts,
                route,
                &self.query,
                self.fragment.as_deref(),
            );
            let page_id = self.instances.page().expect("mounted page instance").id();
            subscriptions.push(S::subscribe_page(page, &context, page_id));
            for (index, layout) in self.layouts.iter().enumerate() {
                let layout_id = self.instances.layouts()[index].id();
                subscriptions.push(S::subscribe_layout(layout, &context, layout_id));
            }
        }
        subscriptions.push(S::subscribe_domains(&self.shared));
        Subscription::batch(subscriptions)
    }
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
    type Message = S::Message;

    fn owner_chain(&self) -> Vec<String> {
        S::OWNER_CHAIN
            .iter()
            .map(|owner| (*owner).to_owned())
            .collect()
    }

    fn owner_of(&self, message: &S::Message) -> &'static str {
        S::owner_of(message)
    }

    fn update(&mut self, message: S::Message) -> Cmd<S::Message> {
        self.dispatch_message(message)
    }

    fn deliver_upstream(&mut self, upstream: S::Upstream) -> Cmd<S::Message> {
        match S::split_upstream(upstream) {
            UpstreamParts::Layout(message) => self.dispatch_layout_message(message),
            UpstreamParts::Domain(message) => S::update_domain(&mut self.shared, message),
        }
    }

    fn subscriptions(&self) -> Subscription<S::Message> {
        self.collect_subscriptions()
    }

    fn resolve_navigation(&mut self, navigation: Nav<S::Route>) -> Option<HistoryAction> {
        match navigation {
            Nav::Push(route) => self.navigate_command(route, true),
            Nav::Replace(route) => self.navigate_command(route, false),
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

    fn take_pending_tasks(&mut self) -> Task<S::Message> {
        Runtime::take_pending_tasks(self)
    }

    fn handle_history_event(&mut self, event: &HistoryEvent) {
        Runtime::handle_history_event(self, event);
    }

    fn update_with_effects(
        &mut self,
        message: S::Message,
    ) -> Result<TurnEffects<S::Message>, WaveLimitExceeded> {
        Runtime::update(self, message)
    }

    fn flush_history(&mut self, driver: &mut impl Driver) {
        Runtime::flush_history(self, driver);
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
    type Message = <T::Spec as AppSpec>::Message;

    fn owner_chain(&self) -> Vec<String> {
        <Runtime<T::Spec> as RuntimeApp>::owner_chain(&**self)
    }

    fn owner_of(&self, message: &Self::Message) -> &'static str {
        <Runtime<T::Spec> as RuntimeApp>::owner_of(&**self, message)
    }

    fn update(&mut self, message: Self::Message) -> Cmd<Self::Message> {
        <Runtime<T::Spec> as RuntimeApp>::update(&mut **self, message)
    }

    fn deliver_upstream(
        &mut self,
        upstream: <Self::Message as OwnerMessage>::Upstream,
    ) -> Cmd<Self::Message> {
        <Runtime<T::Spec> as RuntimeApp>::deliver_upstream(&mut **self, upstream)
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
    ) -> Result<TurnEffects<Self::Message>, WaveLimitExceeded> {
        Runtime::update(&mut **self, message)
    }

    fn flush_history(&mut self, driver: &mut impl Driver) {
        Runtime::flush_history(&mut **self, driver);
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

fn apply_history<D: Driver>(driver: &mut D, action: HistoryAction) {
    match action {
        HistoryAction::Push(location) => driver.push(&location),
        HistoryAction::Replace(location) => driver.replace(&location),
        HistoryAction::Back => driver.back(),
        HistoryAction::Forward => driver.forward(),
    }
}
