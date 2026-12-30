//! A headless fixture application for milestone 2 tests.
//!
//! Reducers are plain functions over state values. The app implements
//! [`RuntimeApp`] by hand, standing in for the glue that `routes!` will
//! generate later. No iced widgets or windows are involved.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use sundae_core::{
    Cmd, HistoryAction, InstanceId, InstanceIdAllocator, Nav, OwnerMessage, RuntimeApp,
    Subscription, Task, UpstreamTarget,
};

/// A test-owned stand-in for a platform HTTP client.
///
/// Each request stays pending until the test responds to it, which lets tests
/// hold work in flight across navigation and deliver results late without any
/// capability traits.
#[derive(Clone, Default)]
pub struct TestNetwork {
    pending: Arc<Mutex<VecDeque<PendingRequest>>>,
}

/// One in-flight request captured by [`TestNetwork`].
pub struct PendingRequest {
    /// Request URL.
    pub url: String,
    responder: oneshot::Sender<Result<String, String>>,
}

impl PendingRequest {
    /// Complete the request with `result`.
    pub fn respond(self, result: Result<String, String>) -> bool {
        self.responder.send(result).is_ok()
    }
}

impl TestNetwork {
    /// Create an empty network.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of requests currently waiting for a response.
    pub fn pending_count(&self) -> usize {
        self.pending.lock().expect("network lock poisoned").len()
    }

    /// Take the oldest pending request.
    pub fn take_pending(&self) -> Option<PendingRequest> {
        self.pending
            .lock()
            .expect("network lock poisoned")
            .pop_front()
    }

    /// Issue a request that resolves when the test responds to it.
    pub fn get(
        &self,
        url: impl Into<String>,
    ) -> impl Future<Output = Result<String, String>> + 'static {
        let (responder, receiver) = oneshot::channel();
        self.pending
            .lock()
            .expect("network lock poisoned")
            .push_back(PendingRequest {
                url: url.into(),
                responder,
            });
        async move {
            receiver.await.unwrap_or_else(|_| {
                Err("request was cancelled before a response arrived".to_owned())
            })
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Login,
    Profile(u32),
    Settings,
    Admin,
}

pub fn route_path(route: &Route) -> String {
    match route {
        Route::Home => "/".to_owned(),
        Route::Login => "/login".to_owned(),
        Route::Profile(id) => format!("/users/{id}"),
        Route::Settings => "/settings".to_owned(),
        Route::Admin => "/admin".to_owned(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionMsg {
    SignIn(String),
    SignOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheMsg {
    EnsureProfile(u32),
    ProfileLoaded(u32, Result<String, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutMsg {
    SetBanner(String),
    RedirectAdmin,
    AgreeSettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageMsg {
    Load,
    Loaded(Result<String, String>),
    EnsureSharedProfile(u32),
    Go(Route),
    SignInAndGoAdmin,
    SignOutAndGoAdmin,
    SignInBannerAndGoAdmin,
    ConflictNavigation,
    AgreeNavigation,
    SetBannerAndGoSettings(String),
}

/// The closed app-level upstream envelope used by every fixture owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upstream {
    Layout(LayoutMsg),
    Session(SessionMsg),
    Cache(CacheMsg),
}

impl From<LayoutMsg> for Upstream {
    fn from(message: LayoutMsg) -> Self {
        Self::Layout(message)
    }
}

impl From<SessionMsg> for Upstream {
    fn from(message: SessionMsg) -> Self {
        Self::Session(message)
    }
}

impl From<CacheMsg> for Upstream {
    fn from(message: CacheMsg) -> Self {
        Self::Cache(message)
    }
}

impl UpstreamTarget for Upstream {
    fn target_rank(&self) -> u32 {
        match self {
            Self::Layout(_) => 2,
            Self::Session(_) | Self::Cache(_) => 0,
        }
    }

    fn target_name(&self) -> &'static str {
        match self {
            Self::Layout(_) => "layout",
            Self::Session(_) => "session",
            Self::Cache(_) => "cache",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppMessage {
    Page {
        target: InstanceId,
        message: PageMsg,
    },
    Layout(LayoutMsg),
    Session(SessionMsg),
    Cache(CacheMsg),
}

macro_rules! impl_owner_message {
    ($message:ty) => {
        impl OwnerMessage for $message {
            type Upstream = Upstream;
            type Route = Route;
        }
    };
}

impl_owner_message!(PageMsg);
impl_owner_message!(LayoutMsg);
impl_owner_message!(SessionMsg);
impl_owner_message!(CacheMsg);
impl_owner_message!(AppMessage);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionState {
    pub signed_in: Option<String>,
}

pub fn session_update(state: &mut SessionState, message: SessionMsg) -> Cmd<SessionMsg> {
    match message {
        SessionMsg::SignIn(name) => state.signed_in = Some(name),
        SessionMsg::SignOut => state.signed_in = None,
    }
    Cmd::none()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LoadState {
    #[default]
    Idle,
    Loading,
    Loaded(String),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheState {
    profiles: HashMap<u32, LoadState>,
}

impl CacheState {
    pub fn get(&self, user_id: u32) -> LoadState {
        self.profiles.get(&user_id).cloned().unwrap_or_default()
    }

    fn set(&mut self, user_id: u32, state: LoadState) {
        self.profiles.insert(user_id, state);
    }
}

pub fn cache_update(
    state: &mut CacheState,
    message: CacheMsg,
    network: &TestNetwork,
) -> Cmd<CacheMsg> {
    match message {
        CacheMsg::EnsureProfile(user_id) => match state.get(user_id) {
            LoadState::Idle | LoadState::Failed(_) => {
                state.set(user_id, LoadState::Loading);
                let response = network.get(format!("/users/{user_id}"));
                let task = Task::future(async move {
                    let result = response.await;
                    CacheMsg::ProfileLoaded(user_id, result)
                });
                Cmd::task(task)
            }
            LoadState::Loading | LoadState::Loaded(_) => Cmd::none(),
        },
        CacheMsg::ProfileLoaded(user_id, result) => {
            state.set(
                user_id,
                match result {
                    Ok(name) => LoadState::Loaded(name),
                    Err(error) => LoadState::Failed(error),
                },
            );
            Cmd::none()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutState {
    pub banner: Option<String>,
}

pub fn layout_update(state: &mut LayoutState, message: LayoutMsg) -> Cmd<LayoutMsg> {
    match message {
        LayoutMsg::SetBanner(text) => {
            state.banner = Some(text);
            Cmd::none()
        }
        LayoutMsg::RedirectAdmin => Cmd::replace(Route::Admin),
        LayoutMsg::AgreeSettings => Cmd::navigate(Route::Settings),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageState {
    Home,
    Login,
    Profile { user_id: u32, load: LoadState },
    Settings,
    Admin,
}

fn page_init(route: &Route, cache: &CacheState) -> PageState {
    match route {
        Route::Home => PageState::Home,
        Route::Login => PageState::Login,
        Route::Profile(user_id) => PageState::Profile {
            user_id: *user_id,
            load: cache.get(*user_id),
        },
        Route::Settings => PageState::Settings,
        Route::Admin => PageState::Admin,
    }
}

pub fn page_update(state: &mut PageState, message: PageMsg, network: &TestNetwork) -> Cmd<PageMsg> {
    match message {
        PageMsg::Load => {
            let PageState::Profile { user_id, load } = state else {
                return Cmd::none();
            };
            *load = LoadState::Loading;
            let user_id = *user_id;
            let response = network.get(format!("/users/{user_id}"));
            let task = Task::future(async move {
                let result = response.await;
                PageMsg::Loaded(result)
            });
            Cmd::task(task)
        }
        PageMsg::Loaded(result) => {
            if let PageState::Profile { load, .. } = state {
                *load = match result {
                    Ok(name) => LoadState::Loaded(name),
                    Err(error) => LoadState::Failed(error),
                };
            }
            Cmd::none()
        }
        PageMsg::EnsureSharedProfile(user_id) => Cmd::send(CacheMsg::EnsureProfile(user_id)),
        PageMsg::Go(route) => Cmd::navigate(route),
        PageMsg::SignInAndGoAdmin => Cmd::batch([
            Cmd::send(SessionMsg::SignIn("ada".to_owned())),
            Cmd::navigate(Route::Admin),
        ]),
        PageMsg::SignOutAndGoAdmin => {
            Cmd::batch([Cmd::send(SessionMsg::SignOut), Cmd::navigate(Route::Admin)])
        }
        PageMsg::SignInBannerAndGoAdmin => Cmd::batch([
            Cmd::send(SessionMsg::SignIn("ada".to_owned())),
            Cmd::send(LayoutMsg::SetBanner("welcome".to_owned())),
            Cmd::navigate(Route::Admin),
        ]),
        PageMsg::ConflictNavigation => Cmd::batch([
            Cmd::send(LayoutMsg::RedirectAdmin),
            Cmd::navigate(Route::Settings),
        ]),
        PageMsg::AgreeNavigation => Cmd::batch([
            Cmd::send(LayoutMsg::AgreeSettings),
            Cmd::navigate(Route::Settings),
        ]),
        PageMsg::SetBannerAndGoSettings(text) => Cmd::batch([
            Cmd::send(LayoutMsg::SetBanner(text)),
            Cmd::navigate(Route::Settings),
        ]),
    }
}

/// A headless app that owns shared domains, one layout, and one page.
pub struct FixtureApp {
    pub session: SessionState,
    pub cache: CacheState,
    pub layout: LayoutState,
    pub page: PageState,
    pub route: Route,
    page_id: InstanceId,
    allocator: InstanceIdAllocator,
    /// Pending requests issued by fixture tasks.
    pub network: TestNetwork,
    log: RefCell<Vec<String>>,
}

impl FixtureApp {
    pub fn new() -> Self {
        let mut allocator = InstanceIdAllocator::new();
        let page_id = allocator.allocate();
        let app = Self {
            session: SessionState::default(),
            cache: CacheState::default(),
            layout: LayoutState::default(),
            page: PageState::Home,
            route: Route::Home,
            page_id,
            allocator,
            network: TestNetwork::new(),
            log: RefCell::new(Vec::new()),
        };
        app.push_log(format!("mount:page#{}:{:?}", page_id.get(), Route::Home));
        app
    }

    pub fn page_id(&self) -> InstanceId {
        self.page_id
    }

    pub fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }

    pub fn page_message(&self, message: PageMsg) -> AppMessage {
        AppMessage::Page {
            target: self.page_id,
            message,
        }
    }

    fn push_log(&self, entry: impl Into<String>) {
        self.log.borrow_mut().push(entry.into());
    }

    fn apply_route(&mut self, route: Route) {
        if route == self.route {
            self.push_log(format!("stay:page#{}:{route:?}", self.page_id.get()));
            return;
        }
        let old_id = self.page_id;
        self.route = route;
        self.page_id = self.allocator.allocate();
        self.page = page_init(&self.route, &self.cache);
        self.push_log(format!("unmount:page#{}", old_id.get()));
        self.push_log(format!(
            "mount:page#{}:{:?}",
            self.page_id.get(),
            self.route
        ));
    }

    fn dispatch(&mut self, message: AppMessage) -> Cmd<AppMessage> {
        match message {
            AppMessage::Page { target, message } => {
                if target != self.page_id {
                    self.push_log(format!("stale:page-result:{}", target.get()));
                    return Cmd::none();
                }
                self.push_log(format!("update:page:{message:?}"));
                let page_id = self.page_id;
                let command = page_update(&mut self.page, message, &self.network);
                command.map_owner(
                    move |message| AppMessage::Page {
                        target: page_id,
                        message,
                    },
                    |upstream| upstream,
                    |navigation| navigation,
                )
            }
            AppMessage::Layout(message) => {
                self.push_log(format!("update:layout:{message:?}"));
                let command = layout_update(&mut self.layout, message);
                command.map_owner(
                    AppMessage::Layout,
                    |upstream| upstream,
                    |navigation| navigation,
                )
            }
            AppMessage::Session(message) => {
                self.push_log(format!("update:session:{message:?}"));
                let command = session_update(&mut self.session, message);
                command.map_owner(
                    AppMessage::Session,
                    |upstream| upstream,
                    |navigation| navigation,
                )
            }
            AppMessage::Cache(message) => {
                self.push_log(format!("update:cache:{message:?}"));
                let command = cache_update(&mut self.cache, message, &self.network);
                command.map_owner(
                    AppMessage::Cache,
                    |upstream| upstream,
                    |navigation| navigation,
                )
            }
        }
    }
}

impl RuntimeApp for FixtureApp {
    type Route = Route;
    type Message = AppMessage;

    fn owner_chain(&self) -> Vec<String> {
        vec!["page".to_owned(), "layout".to_owned(), "shared".to_owned()]
    }

    fn owner_of(&self, message: &AppMessage) -> &'static str {
        match message {
            AppMessage::Page { .. } => "page",
            AppMessage::Layout(_) => "layout",
            AppMessage::Session(_) => "session",
            AppMessage::Cache(_) => "cache",
        }
    }

    fn update(&mut self, message: AppMessage) -> Cmd<AppMessage> {
        self.dispatch(message)
    }

    fn deliver_upstream(&mut self, upstream: Upstream) -> Cmd<AppMessage> {
        match upstream {
            Upstream::Layout(message) => self.dispatch(AppMessage::Layout(message)),
            Upstream::Session(message) => self.dispatch(AppMessage::Session(message)),
            Upstream::Cache(message) => self.dispatch(AppMessage::Cache(message)),
        }
    }

    fn resolve_navigation(&mut self, navigation: Nav<Route>) -> Option<HistoryAction> {
        self.push_log(format!("resolve:{navigation:?}"));
        let (push, mut target) = match navigation {
            Nav::Push(route) => (true, route),
            Nav::Replace(route) => (false, route),
            Nav::Back => {
                self.push_log("history:move");
                return Some(HistoryAction::Back);
            }
            Nav::Forward => {
                self.push_log("history:move");
                return Some(HistoryAction::Forward);
            }
        };
        let initial = target.clone();

        if target == Route::Admin {
            if self.session.signed_in.is_some() {
                self.push_log("guard:admin:allow");
            } else {
                self.push_log("guard:admin:redirect-login");
                target = Route::Login;
            }
        }

        self.apply_route(target.clone());
        let location = route_path(&target);
        if target != initial {
            Some(HistoryAction::Replace(location))
        } else if push {
            Some(HistoryAction::Push(location))
        } else {
            Some(HistoryAction::Replace(location))
        }
    }

    fn subscriptions(&self) -> Subscription<AppMessage> {
        self.push_log("subscriptions");
        Subscription::none()
    }
}
