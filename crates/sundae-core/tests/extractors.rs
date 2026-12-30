//! Production extractor and handler adapter tests.
//!
//! Covers borrowed shared projections, layout scopes, typed path captures,
//! wildcard tails, queries, route info, guards, and lifecycle adapters with
//! higher-ranked lifetimes.

use std::marker::PhantomData;

use serde::Deserialize;
use sundae_core::{
    Cmd, Extractor, FromRef, Guard, GuardResolution, HasCaptures, HasLayout, HasPathTail, HasQuery,
    HasRouteInfo, HasShared, LayoutOwner, OwnerMessage, Path, Query, QueryError, RouteInfo, Scope,
    UpstreamTarget, call_guard, call_init, call_update, call_view, resolve_guards,
};
use sundae_routing::PathTail;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Route {
    Login,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct UserId(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
enum TabsMsg {
    SetTab(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PageMsg {
    Increment,
    SelectTab(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Upstream {
    Tabs(TabsMsg),
}

impl From<TabsMsg> for Upstream {
    fn from(message: TabsMsg) -> Self {
        Self::Tabs(message)
    }
}

impl UpstreamTarget for Upstream {
    fn target_rank(&self) -> u32 {
        1
    }

    fn target_name(&self) -> &'static str {
        "tabs"
    }
}

impl OwnerMessage for PageMsg {
    type Upstream = Upstream;
    type Route = Route;
}

#[derive(Debug)]
struct Session {
    name: String,
    admin: bool,
}

struct Shared {
    session: Session,
}

#[derive(Clone, Copy)]
struct SessionView<'a>(&'a Session);

impl SessionView<'_> {
    fn is_admin(&self) -> bool {
        self.0.admin
    }

    fn name(&self) -> &str {
        &self.0.name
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

struct Tabs {
    open: bool,
}

struct TabsView<'a> {
    open: &'a bool,
}

impl TabsView<'_> {
    fn is_open(&self) -> bool {
        *self.open
    }
}

impl LayoutOwner for Tabs {
    type Message = TabsMsg;
    type View<'a> = TabsView<'a>;

    fn view<'a>(state: &'a Self) -> Self::View<'a> {
        TabsView { open: &state.open }
    }
}

struct AppContext<'a> {
    shared: &'a Shared,
    tabs: Option<&'a Tabs>,
    captures: Vec<String>,
    tail: Option<PathTail>,
    query: &'a str,
    info: RouteInfo<'a>,
}

impl HasShared for AppContext<'_> {
    type Shared = Shared;

    fn shared(&self) -> &Shared {
        self.shared
    }
}

impl HasLayout<Tabs> for AppContext<'_> {
    fn layout(&self) -> &Tabs {
        self.tabs
            .expect("tabs layout must be mounted for this context")
    }
}

impl HasCaptures for AppContext<'_> {
    fn capture_values(&self) -> &[String] {
        &self.captures
    }
}

impl HasQuery for AppContext<'_> {
    fn query_string(&self) -> &str {
        self.query
    }
}

impl HasPathTail for AppContext<'_> {
    fn path_tail(&self) -> &PathTail {
        self.tail.as_ref().expect("wildcard tail present")
    }
}

impl HasRouteInfo for AppContext<'_> {
    fn route_info(&self) -> RouteInfo<'_> {
        self.info
    }
}

fn context<'a>(
    shared: &'a Shared,
    tabs: Option<&'a Tabs>,
    captures: &[&str],
    query: &'a str,
    info: RouteInfo<'a>,
) -> AppContext<'a> {
    AppContext {
        shared,
        tabs,
        captures: captures.iter().map(|value| (*value).to_owned()).collect(),
        tail: None,
        query,
        info,
    }
}

fn shared(admin: bool) -> Shared {
    Shared {
        session: Session {
            name: "ada".to_owned(),
            admin,
        },
    }
}

// --- Guards -----------------------------------------------------------------

fn guard_admin(session: SessionView<'_>) -> Guard<Route> {
    if session.is_admin() {
        Guard::Allow
    } else {
        Guard::Redirect(Route::Login)
    }
}

fn guard_self(
    session: SessionView<'_>,
    path: Path<UserId>,
    scope: Scope<'_, Tabs>,
) -> Guard<Route> {
    if session.name() == "ada" && path.into_inner() == UserId(42) && scope.view().is_open() {
        Guard::Allow
    } else {
        Guard::NotFound
    }
}

fn guard_tuple(path: Path<(UserId, String)>) -> Guard<Route> {
    let (id, slug) = path.into_inner();
    if id == UserId(7) && slug == "intro" {
        Guard::Allow
    } else {
        Guard::NotFound
    }
}

fn guard_tail(tail: PathTail) -> Guard<Route> {
    if tail.as_str() == "docs/a.md" {
        Guard::Allow
    } else {
        Guard::NotFound
    }
}

#[test]
fn guards_dispatch_through_borrowed_extractors() {
    let shared = shared(true);
    let tabs = Tabs { open: true };
    let ctx = context(
        &shared,
        Some(&tabs),
        &["42"],
        "",
        RouteInfo::from_target("/users/42"),
    );

    assert_eq!(call_guard(guard_admin, &ctx), Guard::Allow);
    assert_eq!(call_guard(guard_self, &ctx), Guard::Allow);
}

#[test]
fn guard_redirects_resolve_through_current_state() {
    let shared = shared(false);
    let ctx = context(&shared, None, &[], "", RouteInfo::from_target("/admin"));

    let resolved = resolve_guards(Route::Admin, |route| match route {
        Route::Admin => call_guard(guard_admin, &ctx),
        Route::Login => Guard::Allow,
    })
    .unwrap();
    assert_eq!(resolved, GuardResolution::Allowed(Route::Login));
}

// --- Page and layout lifecycle adapters -------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct ProfileQuery {
    tab: String,
    page: u32,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Profile {
    clicks: u32,
    label: String,
}

fn profile_init(id: Path<UserId>, query: Query<ProfileQuery>) -> (Profile, Cmd<PageMsg>) {
    let label = match query.into_result() {
        Ok(query) => format!("user {} tab {}", id.get().0, query.tab),
        Err(_) => format!("user {}", id.get().0),
    };
    (Profile { clicks: 0, label }, Cmd::none())
}

fn profile_update(
    state: &mut Profile,
    message: PageMsg,
    path: Path<UserId>,
    query: Query<ProfileQuery>,
    session: SessionView<'_>,
    scope: Scope<'_, Tabs>,
) -> Cmd<PageMsg> {
    match message {
        PageMsg::Increment => {
            state.clicks += 1;
            let query_text = query
                .as_ref()
                .map(|query| format!("{}:{}", query.tab, query.page))
                .unwrap_or_else(|_| "invalid".to_owned());
            state.label = format!(
                "{}:{}:{}:{}",
                path.get().0,
                session.name(),
                query_text,
                scope.view().is_open()
            );
            Cmd::none()
        }
        PageMsg::SelectTab(tab) => scope.send(TabsMsg::SetTab(tab)),
    }
}

struct Rendered<'a> {
    text: String,
    _borrow: PhantomData<&'a ()>,
}

impl Rendered<'_> {
    fn text(&self) -> &str {
        &self.text
    }
}

fn profile_view<'a>(
    state: &'a Profile,
    session: SessionView<'_>,
    info: RouteInfo<'_>,
) -> Rendered<'a> {
    Rendered {
        text: format!(
            "{} clicks={} user={} path={}",
            session.name(),
            state.clicks,
            state.label,
            info.path
        ),
        _borrow: PhantomData,
    }
}

#[test]
fn init_update_and_view_dispatch_with_borrowed_extractors() {
    let shared = shared(true);
    let tabs = Tabs { open: true };
    let ctx = context(
        &shared,
        Some(&tabs),
        &["42"],
        "tab=posts&page=2",
        RouteInfo::from_target("/users/42"),
    );

    let (mut state, command) = call_init(profile_init, &ctx);
    assert_eq!(state.label, "user 42 tab posts");
    assert_eq!(command.task_units(), 0);

    let command = call_update(profile_update, &mut state, PageMsg::Increment, &ctx);
    assert_eq!(state.clicks, 1);
    assert_eq!(state.label, "42:ada:posts:2:true");
    assert_eq!(command.task_units(), 0);

    let command = call_update(
        profile_update,
        &mut state,
        PageMsg::SelectTab("activity".to_owned()),
        &ctx,
    );
    assert_eq!(
        command.upstream(),
        &[Upstream::Tabs(TabsMsg::SetTab("activity".to_owned()))]
    );

    let rendered = call_view(profile_view, &state, &ctx);
    assert_eq!(
        rendered.text(),
        "ada clicks=1 user=42:ada:posts:2:true path=/users/42"
    );
}

// --- Typed captures, tails, queries, and route info -------------------------

#[test]
fn path_extracts_one_capture_or_an_ordered_capture_tuple() {
    let shared = shared(true);
    let single = context(
        &shared,
        None,
        &["42"],
        "",
        RouteInfo::from_target("/users/42"),
    );
    assert_eq!(Path::<UserId>::extract(&single).into_inner(), UserId(42));

    let multiple = context(
        &shared,
        None,
        &["7", "intro"],
        "",
        RouteInfo::from_target("/posts/7/intro"),
    );
    assert_eq!(
        Path::<(UserId, String)>::extract(&multiple).into_inner(),
        (UserId(7), "intro".to_owned())
    );

    assert_eq!(call_guard(guard_tuple, &multiple), Guard::Allow);
}

#[test]
fn path_tail_extractor_validates_the_matched_wildcard() {
    let shared = shared(false);
    let mut ctx = context(
        &shared,
        None,
        &["docs/a.md"],
        "",
        RouteInfo::from_target("/files/docs/a.md"),
    );
    ctx.tail = Some(PathTail::parse("docs/a.md").unwrap());

    assert_eq!(call_guard(guard_tail, &ctx), Guard::Allow);
    assert_eq!(PathTail::extract(&ctx).as_str(), "docs/a.md");
}

#[test]
fn query_extractor_returns_parse_errors_as_page_data() {
    let shared = shared(true);
    let ok = context(
        &shared,
        None,
        &[],
        "tab=posts&page=3",
        RouteInfo::from_target("/profile?tab=posts&page=3"),
    );
    assert_eq!(
        Query::<ProfileQuery>::extract(&ok).into_result(),
        Ok(ProfileQuery {
            tab: "posts".to_owned(),
            page: 3,
        })
    );

    let bad = context(
        &shared,
        None,
        &[],
        "tab=posts&page=not-a-number",
        RouteInfo::from_target("/profile?tab=posts&page=not-a-number"),
    );
    assert!(matches!(
        Query::<ProfileQuery>::extract(&bad).into_result(),
        Err(QueryError { .. })
    ));
}

#[test]
fn route_info_splits_path_query_and_fragment() {
    let info = RouteInfo::from_target("/users/42/posts?tab=activity#top");
    assert_eq!(
        info,
        RouteInfo {
            path: "/users/42/posts",
            query: Some("tab=activity"),
            fragment: Some("top"),
        }
    );

    let shared = shared(true);
    let ctx = context(&shared, None, &[], "x=1", info);
    assert_eq!(RouteInfo::extract(&ctx), info);
}
