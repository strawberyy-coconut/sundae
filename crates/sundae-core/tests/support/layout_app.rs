//! A headless layout, extractor, guard, and shared-state fixture.
//!
//! Pages and layouts are ordinary reducer functions. The fixture runtime uses
//! the production handler adapters, extractors, instance-set transitions, and
//! guard redirect resolver without any iced widgets.

use std::cell::RefCell;

use serde::Deserialize;
use sundae_core::{
    Capture, Cmd, Extractor, FromRef, Guard, GuardResolution, HasCaptures, HasLayout, HasQuery,
    HasRouteInfo, HasShared, InstanceId, InstanceIdAllocator, InstanceKey, InstanceSet,
    LayoutOwner, Nav, NavAccumulator, NodeId, OwnerMessage, Path, Query, RouteChain, RouteInfo,
    Scope, UpstreamTarget, call_guard, call_init, call_update, drain_upstream_waves,
    plan_transition, resolve_guards,
};
use sundae_routing::{normalize_path, split_target};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UserId(pub u64);

impl UserId {
    pub fn value(&self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Login,
    Admin,
    Loop,
    Profile(u64),
    Settings(u64),
}

// --- Messages ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionMsg {
    SignIn { id: u64, admin: bool },
    SignOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsMsg {
    SetGreeting(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellMsg {
    SetBanner(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabsMsg {
    Select(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageMsg {
    Increment,
    SelectTab(String),
    SignOutAndGoSettings,
    SetGreeting(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upstream {
    Tabs(TabsMsg),
    Shell(ShellMsg),
    Session(SessionMsg),
    Settings(SettingsMsg),
}

impl From<TabsMsg> for Upstream {
    fn from(message: TabsMsg) -> Self {
        Self::Tabs(message)
    }
}
impl From<ShellMsg> for Upstream {
    fn from(message: ShellMsg) -> Self {
        Self::Shell(message)
    }
}
impl From<SessionMsg> for Upstream {
    fn from(message: SessionMsg) -> Self {
        Self::Session(message)
    }
}
impl From<SettingsMsg> for Upstream {
    fn from(message: SettingsMsg) -> Self {
        Self::Settings(message)
    }
}

impl UpstreamTarget for Upstream {
    fn target_rank(&self) -> u32 {
        match self {
            Self::Tabs(_) => 3,
            Self::Shell(_) => 2,
            Self::Session(_) | Self::Settings(_) => 0,
        }
    }

    fn target_name(&self) -> &'static str {
        match self {
            Self::Tabs(_) => "tabs",
            Self::Shell(_) => "shell",
            Self::Session(_) => "session",
            Self::Settings(_) => "settings",
        }
    }
}

macro_rules! owner_message {
    ($message:ty) => {
        impl OwnerMessage for $message {
            type Upstream = Upstream;
            type Route = Route;
        }
    };
}

owner_message!(SessionMsg);
owner_message!(SettingsMsg);
owner_message!(ShellMsg);
owner_message!(TabsMsg);
owner_message!(PageMsg);

/// The app-level message enum that lifts every owner's command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FixtureMessage {
    Page(PageMsg),
    Tabs(TabsMsg),
    Shell(ShellMsg),
    Session(SessionMsg),
    Settings(SettingsMsg),
}

owner_message!(FixtureMessage);

fn lift_page(command: Cmd<PageMsg>) -> Cmd<FixtureMessage> {
    command.map_owner(
        FixtureMessage::Page,
        |upstream| upstream,
        |navigation| navigation,
    )
}

fn lift_tabs(command: Cmd<TabsMsg>) -> Cmd<FixtureMessage> {
    command.map_owner(
        FixtureMessage::Tabs,
        |upstream| upstream,
        |navigation| navigation,
    )
}

fn lift_shell(command: Cmd<ShellMsg>) -> Cmd<FixtureMessage> {
    command.map_owner(
        FixtureMessage::Shell,
        |upstream| upstream,
        |navigation| navigation,
    )
}

fn lift_session(command: Cmd<SessionMsg>) -> Cmd<FixtureMessage> {
    command.map_owner(
        FixtureMessage::Session,
        |upstream| upstream,
        |navigation| navigation,
    )
}

fn lift_settings(command: Cmd<SettingsMsg>) -> Cmd<FixtureMessage> {
    command.map_owner(
        FixtureMessage::Settings,
        |upstream| upstream,
        |navigation| navigation,
    )
}

// --- Shared state and projections -------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionState {
    pub signed_in: bool,
    pub user_id: Option<u64>,
    pub admin: bool,
}

#[derive(Clone, Copy)]
pub struct SessionView<'a>(&'a SessionState);

impl SessionView<'_> {
    pub fn is_signed_in(&self) -> bool {
        self.0.signed_in
    }

    pub fn is_admin(&self) -> bool {
        self.0.admin
    }

    pub fn user_id(&self) -> Option<u64> {
        self.0.user_id
    }
}

impl<'a> FromRef<'a, Shared> for SessionView<'a> {
    fn from_ref(shared: &'a Shared) -> Self {
        Self(&shared.session)
    }
}

impl<'a, C: HasShared<Shared = Shared>> Extractor<'a, C> for SessionView<'a> {
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsState {
    pub greeting: String,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            greeting: "hello".to_owned(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct SettingsView<'a>(&'a SettingsState);

impl SettingsView<'_> {
    pub fn greeting(&self) -> &str {
        &self.0.greeting
    }
}

impl<'a> FromRef<'a, Shared> for SettingsView<'a> {
    fn from_ref(shared: &'a Shared) -> Self {
        Self(&shared.settings)
    }
}

impl<'a, C: HasShared<Shared = Shared>> Extractor<'a, C> for SettingsView<'a> {
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub session: SessionState,
    pub settings: SettingsState,
}

// --- Layouts ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub banner: String,
}

pub struct ShellView<'a> {
    banner: &'a str,
}

impl ShellView<'_> {
    pub fn banner(&self) -> &str {
        self.banner
    }
}

impl LayoutOwner for Shell {
    type Message = ShellMsg;
    type View<'a> = ShellView<'a>;

    fn view<'a>(state: &'a Self) -> Self::View<'a> {
        ShellView {
            banner: &state.banner,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tabs {
    pub tab: String,
    pub user_id: u64,
    pub shell_banner_at_mount: String,
}

pub struct TabsView<'a> {
    tab: &'a str,
    user_id: u64,
}

impl TabsView<'_> {
    pub fn tab(&self) -> &str {
        self.tab
    }

    pub fn user_id(&self) -> u64 {
        self.user_id
    }
}

impl LayoutOwner for Tabs {
    type Message = TabsMsg;
    type View<'a> = TabsView<'a>;

    fn view<'a>(state: &'a Self) -> Self::View<'a> {
        TabsView {
            tab: &state.tab,
            user_id: state.user_id,
        }
    }
}

// --- Pages ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PageQuery {
    pub tab: String,
    pub page: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomePage {
    pub clicks: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginPage {
    pub clicks: u32,
    pub signed_in_at_mount: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilePage {
    pub user_id: u64,
    pub clicks: u32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPage {
    pub user_id: u64,
    pub clicks: u32,
    pub greeting_at_mount: String,
    pub observed_greeting: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdminPage {
    pub clicks: u32,
    pub signed_in_at_mount: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoopPage;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageState {
    Home(HomePage),
    Login(LoginPage),
    Admin(AdminPage),
    Loop(LoopPage),
    Profile(ProfilePage),
    Settings(SettingsPage),
}

// --- Guards -----------------------------------------------------------------

fn guard_kind<R>(guard: &Guard<R>) -> &'static str {
    match guard {
        Guard::Allow => "allow",
        Guard::Redirect(_) => "redirect",
        Guard::NotFound => "not-found",
    }
}

pub fn users_guard(session: SessionView<'_>) -> Guard<Route> {
    if session.is_signed_in() {
        Guard::Allow
    } else {
        Guard::Redirect(Route::Login)
    }
}

pub fn tabs_guard(session: SessionView<'_>) -> Guard<Route> {
    if session.is_signed_in() {
        Guard::Allow
    } else {
        Guard::Redirect(Route::Login)
    }
}

pub fn require_self(session: SessionView<'_>, path: Path<UserId>) -> Guard<Route> {
    if session.is_admin() {
        return Guard::Allow;
    }
    match session.user_id() {
        Some(id) if id == path.get().0 => Guard::Allow,
        Some(_) => Guard::NotFound,
        None => Guard::Redirect(Route::Login),
    }
}

pub fn admin_guard(session: SessionView<'_>) -> Guard<Route> {
    if session.is_admin() {
        Guard::Allow
    } else if session.is_signed_in() {
        Guard::NotFound
    } else {
        Guard::Redirect(Route::Login)
    }
}

pub fn loop_guard() -> Guard<Route> {
    Guard::Redirect(Route::Loop)
}

// --- Reducers ---------------------------------------------------------------

pub fn session_update(state: &mut SessionState, message: SessionMsg) -> Cmd<SessionMsg> {
    match message {
        SessionMsg::SignIn { id, admin } => {
            state.signed_in = true;
            state.user_id = Some(id);
            state.admin = admin;
        }
        SessionMsg::SignOut => {
            state.signed_in = false;
            state.user_id = None;
            state.admin = false;
        }
    }
    Cmd::none()
}

pub fn settings_domain_update(state: &mut SettingsState, message: SettingsMsg) -> Cmd<SettingsMsg> {
    match message {
        SettingsMsg::SetGreeting(text) => state.greeting = text,
    }
    Cmd::none()
}

pub fn shell_init() -> (Shell, Cmd<ShellMsg>) {
    (
        Shell {
            banner: "shell".to_owned(),
        },
        Cmd::none(),
    )
}

pub fn shell_update(
    state: &mut Shell,
    message: ShellMsg,
    session: SessionView<'_>,
) -> Cmd<ShellMsg> {
    match message {
        ShellMsg::SetBanner(text) => {
            state.banner = if session.is_admin() {
                text
            } else {
                format!("guest:{text}")
            };
        }
    }
    Cmd::none()
}

pub fn tabs_init(id: Path<UserId>, shell: Scope<'_, Shell>) -> (Tabs, Cmd<TabsMsg>) {
    (
        Tabs {
            tab: "overview".to_owned(),
            user_id: id.get().0,
            shell_banner_at_mount: shell.view().banner().to_owned(),
        },
        Cmd::none(),
    )
}

pub fn tabs_update(
    state: &mut Tabs,
    message: TabsMsg,
    id: Path<UserId>,
    shell: Scope<'_, Shell>,
) -> Cmd<TabsMsg> {
    match message {
        TabsMsg::Select(tab) => {
            state.tab = tab;
            let banner = format!("tab:{}:{}:{}", id.get().0, state.tab, shell.view().banner());
            shell.send(ShellMsg::SetBanner(banner))
        }
    }
}

pub fn home_init() -> (HomePage, Cmd<PageMsg>) {
    (HomePage::default(), Cmd::none())
}

pub fn home_update(
    state: &mut HomePage,
    message: PageMsg,
    session: SessionView<'_>,
) -> Cmd<PageMsg> {
    if let PageMsg::Increment = message {
        state.clicks += if session.is_signed_in() { 2 } else { 1 };
    }
    Cmd::none()
}

pub fn login_init(session: SessionView<'_>) -> (LoginPage, Cmd<PageMsg>) {
    (
        LoginPage {
            clicks: 0,
            signed_in_at_mount: session.is_signed_in(),
        },
        Cmd::none(),
    )
}

pub fn login_update(
    state: &mut LoginPage,
    message: PageMsg,
    _session: SessionView<'_>,
) -> Cmd<PageMsg> {
    if let PageMsg::Increment = message {
        state.clicks += 1;
    }
    Cmd::none()
}

pub fn admin_init(session: SessionView<'_>) -> (AdminPage, Cmd<PageMsg>) {
    (
        AdminPage {
            clicks: 0,
            signed_in_at_mount: session.is_signed_in(),
        },
        Cmd::none(),
    )
}

pub fn admin_update(
    state: &mut AdminPage,
    message: PageMsg,
    _session: SessionView<'_>,
) -> Cmd<PageMsg> {
    if let PageMsg::Increment = message {
        state.clicks += 1;
    }
    Cmd::none()
}

pub fn loop_init() -> (LoopPage, Cmd<PageMsg>) {
    (LoopPage, Cmd::none())
}

pub fn loop_update(state: &mut LoopPage, _message: PageMsg) -> Cmd<PageMsg> {
    let _ = state;
    Cmd::none()
}

pub fn profile_init(
    id: Path<UserId>,
    query: Query<PageQuery>,
    session: SessionView<'_>,
    tabs: Scope<'_, Tabs>,
) -> (ProfilePage, Cmd<PageMsg>) {
    let label = match query.as_ref() {
        Ok(query) => format!(
            "user={} tab={} page={} admin={} tabs_tab={}",
            id.get().0,
            query.tab,
            query.page,
            session.is_admin(),
            tabs.view().tab()
        ),
        Err(_) => format!("user={} invalid-query", id.get().0),
    };
    (
        ProfilePage {
            user_id: id.get().0,
            clicks: 0,
            label,
        },
        Cmd::none(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn profile_update(
    state: &mut ProfilePage,
    message: PageMsg,
    id: Path<UserId>,
    query: Query<PageQuery>,
    session: SessionView<'_>,
    tabs: Scope<'_, Tabs>,
    shell: Scope<'_, Shell>,
) -> Cmd<PageMsg> {
    match message {
        PageMsg::Increment => {
            state.clicks += 1;
            let query_tab = match query.as_ref() {
                Ok(query) => query.tab.as_str(),
                Err(_) => "invalid",
            };
            state.label = format!(
                "user={} query={} tabs={} shell={} admin={}",
                id.get().0,
                query_tab,
                tabs.view().tab(),
                shell.view().banner(),
                session.is_admin()
            );
            Cmd::none()
        }
        PageMsg::SelectTab(tab) => tabs.send(TabsMsg::Select(tab)),
        PageMsg::SignOutAndGoSettings => Cmd::batch([
            Cmd::send(SessionMsg::SignOut),
            Cmd::replace(Route::Settings(state.user_id)),
        ]),
        PageMsg::SetGreeting(_) => Cmd::none(),
    }
}

pub fn settings_init(
    id: Path<UserId>,
    session: SessionView<'_>,
    settings: SettingsView<'_>,
    tabs: Scope<'_, Tabs>,
) -> (SettingsPage, Cmd<PageMsg>) {
    let greeting = settings.greeting().to_owned();
    (
        SettingsPage {
            user_id: id.get().0,
            clicks: 0,
            greeting_at_mount: format!("{greeting}:admin={}", session.is_admin()),
            observed_greeting: format!("{}:{}", greeting, tabs.view().tab()),
        },
        Cmd::none(),
    )
}

pub fn settings_update(
    state: &mut SettingsPage,
    message: PageMsg,
    settings: SettingsView<'_>,
    tabs: Scope<'_, Tabs>,
) -> Cmd<PageMsg> {
    match message {
        PageMsg::Increment => {
            state.clicks += 1;
            state.observed_greeting = format!("{}:{}", settings.greeting(), tabs.view().tab());
            Cmd::none()
        }
        PageMsg::SelectTab(tab) => tabs.send(TabsMsg::Select(tab)),
        PageMsg::SetGreeting(text) => Cmd::send(SettingsMsg::SetGreeting(text)),
        PageMsg::SignOutAndGoSettings => Cmd::none(),
    }
}

// --- Extraction context -----------------------------------------------------

pub struct Ctx<'a> {
    shared: &'a Shared,
    shell: Option<&'a Shell>,
    tabs: Option<&'a Tabs>,
    captures: Vec<String>,
    query: String,
    path: String,
    fragment: Option<String>,
}

impl<'a> Ctx<'a> {
    pub fn new(
        shared: &'a Shared,
        shell: Option<&'a Shell>,
        tabs: Option<&'a Tabs>,
        route: &Route,
        query: &str,
        fragment: Option<&str>,
    ) -> Self {
        Self {
            shared,
            shell,
            tabs,
            captures: captures_for(route),
            query: query.to_owned(),
            path: path_for(route),
            fragment: fragment.map(str::to_owned),
        }
    }
}

impl HasShared for Ctx<'_> {
    type Shared = Shared;

    fn shared(&self) -> &Shared {
        self.shared
    }
}

impl HasLayout<Shell> for Ctx<'_> {
    fn layout(&self) -> &Shell {
        self.shell.expect("shell layout must be mounted")
    }
}

impl HasLayout<Tabs> for Ctx<'_> {
    fn layout(&self) -> &Tabs {
        self.tabs.expect("tabs layout must be mounted")
    }
}

impl HasCaptures for Ctx<'_> {
    fn capture_values(&self) -> &[String] {
        &self.captures
    }
}

impl HasQuery for Ctx<'_> {
    fn query_string(&self) -> &str {
        &self.query
    }
}

impl HasRouteInfo for Ctx<'_> {
    fn route_info(&self) -> RouteInfo<'_> {
        RouteInfo {
            path: &self.path,
            query: (!self.query.is_empty()).then_some(self.query.as_str()),
            fragment: self.fragment.as_deref(),
        }
    }
}

fn captures_for(route: &Route) -> Vec<String> {
    match route {
        Route::Profile(id) | Route::Settings(id) => vec![id.to_string()],
        _ => Vec::new(),
    }
}

fn path_for(route: &Route) -> String {
    match route {
        Route::Home => "/".to_owned(),
        Route::Login => "/login".to_owned(),
        Route::Admin => "/admin".to_owned(),
        Route::Loop => "/loop".to_owned(),
        Route::Profile(id) => format!("/users/{id}"),
        Route::Settings(id) => format!("/users/{id}/settings"),
    }
}

pub fn route_label(route: &Route) -> String {
    path_for(route)
}

// --- Identity chains --------------------------------------------------------

const NODE_SHELL: NodeId = NodeId::new(1);
const NODE_TABS: NodeId = NodeId::new(2);
const NODE_HOME: NodeId = NodeId::new(3);
const NODE_LOGIN: NodeId = NodeId::new(4);
const NODE_ADMIN: NodeId = NodeId::new(5);
const NODE_LOOP: NodeId = NodeId::new(6);
const NODE_PROFILE: NodeId = NodeId::new(7);
const NODE_SETTINGS: NodeId = NodeId::new(8);

pub fn chain_for(route: &Route) -> RouteChain {
    let shell = InstanceKey::new(NODE_SHELL, []);
    match route {
        Route::Home => RouteChain::new([shell], InstanceKey::new(NODE_HOME, [])),
        Route::Login => RouteChain::new([shell], InstanceKey::new(NODE_LOGIN, [])),
        Route::Admin => RouteChain::new([shell], InstanceKey::new(NODE_ADMIN, [])),
        Route::Loop => RouteChain::new([shell], InstanceKey::new(NODE_LOOP, [])),
        Route::Profile(id) => RouteChain::new(
            [
                shell,
                InstanceKey::new(NODE_TABS, [Capture::new("id", id.to_string())]),
            ],
            InstanceKey::new(NODE_PROFILE, [Capture::new("id", id.to_string())]),
        ),
        Route::Settings(id) => RouteChain::new(
            [
                shell,
                InstanceKey::new(NODE_TABS, [Capture::new("id", id.to_string())]),
            ],
            InstanceKey::new(NODE_SETTINGS, [Capture::new("id", id.to_string())]),
        ),
    }
}

fn has_tabs(route: &Route) -> bool {
    matches!(route, Route::Profile(_) | Route::Settings(_))
}

// --- Fixture runtime --------------------------------------------------------

pub struct PageInstance {
    pub state: PageState,
    pub id: InstanceId,
}

pub struct LayoutApp {
    pub shared: Shared,
    pub shell: Option<Shell>,
    pub tabs: Option<Tabs>,
    pub page: Option<PageInstance>,
    pub route: Option<Route>,
    pub query: String,
    pub fragment: Option<String>,
    instances: InstanceSet,
    allocator: InstanceIdAllocator,
    log: RefCell<Vec<String>>,
}

impl LayoutApp {
    pub fn new(shared: Shared) -> Self {
        Self {
            shared,
            shell: None,
            tabs: None,
            page: None,
            route: None,
            query: String::new(),
            fragment: None,
            instances: InstanceSet::new(),
            allocator: InstanceIdAllocator::new(),
            log: RefCell::new(Vec::new()),
        }
    }

    pub fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }

    fn push_log(&self, entry: impl Into<String>) {
        self.log.borrow_mut().push(entry.into());
    }

    pub fn page_id(&self) -> Option<InstanceId> {
        self.instances.page().map(|page| page.id())
    }

    pub fn layout_ids(&self) -> Vec<InstanceId> {
        self.instances
            .layouts()
            .iter()
            .map(|layout| layout.id())
            .collect()
    }

    pub fn shell_id(&self) -> Option<InstanceId> {
        self.instances.layouts().first().map(|layout| layout.id())
    }

    pub fn tabs_id(&self) -> Option<InstanceId> {
        self.instances.layouts().get(1).map(|layout| layout.id())
    }

    pub fn visit(&mut self, target: &str) {
        let target = split_target(target);
        let path = match normalize_path(target.path) {
            Ok(path) => path,
            Err(_) => {
                self.clear_to_not_found("invalid-path");
                return;
            }
        };
        let route = match parse_path(&path) {
            Some(route) => route,
            None => {
                self.clear_to_not_found("not-found");
                return;
            }
        };
        self.resolve_to(
            route,
            target.query.unwrap_or("").to_owned(),
            target.fragment.map(str::to_owned),
        );
    }

    pub fn send_page(&mut self, message: PageMsg) {
        if self.page.is_none() {
            return;
        }
        self.push_log(format!("update:page:{message:?}"));
        let command = self.dispatch_page_update(message);
        let mut navigation = NavAccumulator::new();
        let initial = absorb(command, "page", &mut navigation);
        let owners = ["page", "tabs", "shell", "session", "settings"];
        let drain = drain_upstream_waves(initial, &owners, |upstream| {
            let owner = upstream.target_name();
            let command = self.deliver_upstream(upstream);
            absorb(command, owner, &mut navigation)
        });
        if let Err(error) = drain {
            self.push_log(format!("wave-limit:{}", error.limit()));
            return;
        }
        if let Some(intent) = navigation.into_intent() {
            self.apply_nav(intent);
        }
    }

    fn apply_nav(&mut self, navigation: Nav<Route>) {
        match navigation {
            Nav::Push(route) | Nav::Replace(route) => {
                let query = self.query.clone();
                let fragment = self.fragment.clone();
                self.resolve_to(route, query, fragment);
            }
            Nav::Back | Nav::Forward => self.push_log("history-move"),
        }
    }

    fn resolve_to(&mut self, route: Route, query: String, fragment: Option<String>) {
        self.push_log(format!("resolve:{}", path_for(&route)));
        let result = resolve_guards(route, |candidate| {
            self.evaluate_guards(candidate, &query, fragment.as_deref())
        });
        match result {
            Ok(GuardResolution::Allowed(route)) => self.commit(route, query, fragment),
            Ok(GuardResolution::NotFound) => self.clear_to_not_found("not-found"),
            Err(error) => {
                let chain = error
                    .chain()
                    .iter()
                    .map(route_label)
                    .collect::<Vec<_>>()
                    .join("->");
                self.push_log(format!("redirect-loop:{chain}"));
                self.clear_to_not_found("loop-fallback");
            }
        }
    }

    fn evaluate_guards(
        &mut self,
        candidate: &Route,
        query: &str,
        fragment: Option<&str>,
    ) -> Guard<Route> {
        let LayoutApp {
            shared,
            shell,
            tabs,
            log,
            ..
        } = self;
        let ctx = Ctx::new(
            shared,
            shell.as_ref(),
            tabs.as_ref(),
            candidate,
            query,
            fragment,
        );
        let record = |name: &str, guard: Guard<Route>| {
            log.borrow_mut()
                .push(format!("guard:{name}:{}", guard_kind(&guard)));
        };

        match candidate {
            Route::Home | Route::Login => Guard::Allow,
            Route::Admin => {
                let guard = call_guard(admin_guard, &ctx);
                record("admin", guard.clone());
                guard
            }
            Route::Loop => {
                let guard = call_guard(loop_guard, &ctx);
                record("loop", guard.clone());
                guard
            }
            Route::Profile(_) | Route::Settings(_) => {
                let users = call_guard(users_guard, &ctx);
                record("users", users.clone());
                let tabs = call_guard(tabs_guard, &ctx);
                record("tabs", tabs.clone());
                let own = call_guard(require_self, &ctx);
                record("self", own.clone());
                for guard in [users, tabs, own] {
                    if !matches!(guard, Guard::Allow) {
                        return guard;
                    }
                }
                Guard::Allow
            }
        }
    }

    fn commit(&mut self, route: Route, query: String, fragment: Option<String>) {
        let target_chain = chain_for(&route);
        let plan = plan_transition(self.instances.chain().as_ref(), &target_chain);
        let keep_shell = plan.kept_layouts() >= 1;
        let keep_tabs = plan.kept_layouts() >= 2;

        if plan.unmount_page()
            && let Some(page) = self.instances.page()
        {
            self.push_log(format!("unmount:page#{}", page.id().get()));
        }
        if self.tabs.is_some() && !keep_tabs {
            self.push_log("unmount:tabs");
        }
        if self.shell.is_some() && !keep_shell {
            self.push_log("unmount:shell");
        }
        if plan.unmount_page() {
            self.page = None;
        }
        if !keep_tabs {
            self.tabs = None;
        }
        if !keep_shell {
            self.shell = None;
        }

        self.instances.apply(&target_chain, &mut self.allocator);

        if self.shell.is_none() {
            let state = {
                let ctx = Ctx::new(
                    &self.shared,
                    None,
                    None,
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                call_init(shell_init, &ctx).0
            };
            self.push_log("mount:shell");
            self.shell = Some(state);
        }

        let want_tabs = has_tabs(&route);
        if want_tabs && self.tabs.is_none() {
            let state = {
                let ctx = Ctx::new(
                    &self.shared,
                    self.shell.as_ref(),
                    None,
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                call_init(tabs_init, &ctx).0
            };
            self.push_log("mount:tabs");
            self.tabs = Some(state);
        }

        if self.page.is_none() {
            let state = self.mount_page(&route, &query, fragment.as_deref());
            self.push_log(format!("mount:page:{}", path_for(&route)));
            let id = self
                .instances
                .page()
                .expect("transition mounted a page")
                .id();
            self.page = Some(PageInstance { state, id });
        }

        self.route = Some(route);
        self.query = query;
        self.fragment = fragment;
    }

    fn mount_page(&self, route: &Route, query: &str, fragment: Option<&str>) -> PageState {
        let ctx = Ctx::new(
            &self.shared,
            self.shell.as_ref(),
            self.tabs.as_ref(),
            route,
            query,
            fragment,
        );
        match route {
            Route::Home => PageState::Home(call_init(home_init, &ctx).0),
            Route::Login => PageState::Login(call_init(login_init, &ctx).0),
            Route::Admin => PageState::Admin(call_init(admin_init, &ctx).0),
            Route::Loop => PageState::Loop(call_init(loop_init, &ctx).0),
            Route::Profile(_) => PageState::Profile(call_init(profile_init, &ctx).0),
            Route::Settings(_) => PageState::Settings(call_init(settings_init, &ctx).0),
        }
    }

    fn clear_to_not_found(&mut self, reason: &str) {
        if let Some(page) = self.instances.page() {
            self.push_log(format!("unmount:page#{}", page.id().get()));
        }
        if self.tabs.is_some() {
            self.push_log("unmount:tabs");
        }
        if self.shell.is_some() {
            self.push_log("unmount:shell");
        }
        self.page = None;
        self.tabs = None;
        self.shell = None;
        self.route = None;
        self.query.clear();
        self.fragment = None;
        self.instances = InstanceSet::new();
        self.push_log(format!("state:{reason}"));
    }

    fn dispatch_page_update(&mut self, message: PageMsg) -> Cmd<FixtureMessage> {
        let Some(route) = self.route.clone() else {
            return Cmd::none();
        };
        let query = self.query.clone();
        let fragment = self.fragment.clone();
        let LayoutApp {
            shared,
            shell,
            tabs,
            page,
            ..
        } = self;
        let Some(page) = page.as_mut() else {
            return Cmd::none();
        };
        match &mut page.state {
            PageState::Home(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(home_update, state, message, &ctx))
            }
            PageState::Login(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(login_update, state, message, &ctx))
            }
            PageState::Admin(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(admin_update, state, message, &ctx))
            }
            PageState::Loop(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(loop_update, state, message, &ctx))
            }
            PageState::Profile(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(profile_update, state, message, &ctx))
            }
            PageState::Settings(state) => {
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_page(call_update(settings_update, state, message, &ctx))
            }
        }
    }

    fn deliver_upstream(&mut self, upstream: Upstream) -> Cmd<FixtureMessage> {
        match upstream {
            Upstream::Tabs(message) => {
                self.push_log(format!("update:tabs:{message:?}"));
                let Some(route) = self.route.clone() else {
                    return Cmd::none();
                };
                let query = self.query.clone();
                let fragment = self.fragment.clone();
                let LayoutApp {
                    shared,
                    shell,
                    tabs,
                    ..
                } = self;
                let Some(tabs) = tabs.as_mut() else {
                    return Cmd::none();
                };
                let ctx = Ctx::new(
                    shared,
                    shell.as_ref(),
                    None,
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_tabs(call_update(tabs_update, tabs, message, &ctx))
            }
            Upstream::Shell(message) => {
                self.push_log(format!("update:shell:{message:?}"));
                let Some(route) = self.route.clone() else {
                    return Cmd::none();
                };
                let query = self.query.clone();
                let fragment = self.fragment.clone();
                let LayoutApp {
                    shared,
                    shell,
                    tabs,
                    ..
                } = self;
                let Some(shell_state) = shell.as_mut() else {
                    return Cmd::none();
                };
                let ctx = Ctx::new(
                    shared,
                    None,
                    tabs.as_ref(),
                    &route,
                    &query,
                    fragment.as_deref(),
                );
                lift_shell(call_update(shell_update, shell_state, message, &ctx))
            }
            Upstream::Session(message) => {
                self.push_log(format!("update:session:{message:?}"));
                lift_session(session_update(&mut self.shared.session, message))
            }
            Upstream::Settings(message) => {
                self.push_log(format!("update:settings:{message:?}"));
                lift_settings(settings_domain_update(&mut self.shared.settings, message))
            }
        }
    }
}

fn absorb<M>(
    command: Cmd<M>,
    emitter: &str,
    navigation: &mut NavAccumulator<Route>,
) -> Vec<Upstream>
where
    M: OwnerMessage<Upstream = Upstream, Route = Route>,
{
    let (_task, upstream, intent) = command.into_parts();
    if let Some(intent) = intent {
        navigation.record(emitter, intent);
    }
    upstream
}

fn parse_path(path: &str) -> Option<Route> {
    match path {
        "/" => Some(Route::Home),
        "/login" => Some(Route::Login),
        "/admin" => Some(Route::Admin),
        "/loop" => Some(Route::Loop),
        _ => {
            let rest = path.strip_prefix("/users/")?;
            if let Some((id, "")) = rest.split_once("/settings") {
                return id.parse().ok().map(Route::Settings);
            }
            rest.parse().ok().map(Route::Profile)
        }
    }
}
