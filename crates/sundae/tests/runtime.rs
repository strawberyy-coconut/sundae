//! Integration tests for the runtime glue generated when `routes!` declares a
//! root state scope and layout/page lifecycle modules.

use std::fmt;

use serde::Deserialize;
use sundae::{
    History, HistoryAction, MemoryHistory, Path, PathTail, Query, RouteInfo, Scope, Task,
    UpstreamTarget, run_turn,
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UserId(pub u64);

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SearchQuery {
    pub tab: String,
    pub page: u32,
}

mod app {
    #![allow(dead_code)]

    use super::{SearchQuery, UserId};
    use sundae::{Guard, Path, PathTail, Scope};

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Shared {
        pub session: session::State,
    }

    pub mod session {
        use super::Cmd;
        use sundae::FromRef;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct State {
            pub signed_in: bool,
            pub user: Option<u64>,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            SignIn(u64),
            SignOut,
        }

        pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
            match message {
                Message::SignIn(user) => {
                    state.signed_in = true;
                    state.user = Some(user);
                }
                Message::SignOut => {
                    state.signed_in = false;
                    state.user = None;
                }
            }
            Cmd::none()
        }

        #[derive(Clone, Copy)]
        pub struct View<'a>(&'a State);

        impl View<'_> {
            pub fn is_signed_in(&self) -> bool {
                self.0.signed_in
            }

            pub fn user(&self) -> Option<u64> {
                self.0.user
            }
        }

        impl<'a> FromRef<'a> for View<'a> {
            type Source = super::Shared;

            fn from_ref(shared: &'a super::Shared) -> Self {
                Self(&shared.session)
            }
        }

        pub fn subscriptions(_state: &State) -> sundae::Subscription<Message> {
            sundae::Subscription::none()
        }
    }

    pub mod state {
        use super::{Cmd, Shared};

        pub type State = Shared;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Session(super::session::Message),
        }

        pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
            match message {
                Message::Session(message) => super::session::update(&mut state.session, message)
                    .map_message(Message::Session),
            }
        }

        pub fn subscriptions(state: &State) -> sundae::Subscription<Message> {
            super::session::subscriptions(&state.session).map(Message::Session)
        }
    }

    pub mod shell {
        use super::Cmd;
        use sundae::LayoutOwner;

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
            type Message = Message;
            type View<'a> = ShellView<'a>;

            fn view<'a>(state: &'a Self) -> Self::View<'a> {
                ShellView {
                    banner: &state.banner,
                }
            }
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            SetBanner(String),
        }

        #[sundae::layout]
        impl Shell {
            pub fn init(session: super::session::View<'_>) -> (Shell, Cmd<Message>) {
                let banner = if session.is_signed_in() {
                    "signed-in".to_owned()
                } else {
                    "guest".to_owned()
                };
                (Shell { banner }, Cmd::none())
            }

            pub fn update(
                state: &mut Shell,
                message: Message,
                session: super::session::View<'_>,
            ) -> Cmd<Message> {
                match message {
                    Message::SetBanner(banner) => {
                        state.banner = if session.is_signed_in() {
                            banner
                        } else {
                            format!("guest:{banner}")
                        };
                    }
                }
                Cmd::none()
            }

            pub fn view<'a, M>(
                layout: &'a Shell,
                session: super::session::View<'_>,
                outlet: sundae::Element<'a, M>,
            ) -> sundae::Element<'a, M>
            where
                M: From<Message> + Clone + 'a,
            {
                let status = format!("signed={}", session.is_signed_in());
                let lead: sundae::Element<'a, M> =
                    sundae::widget::text(layout.banner.as_str()).into();
                let status: sundae::Element<'a, M> = sundae::widget::text(status).into();
                let action: sundae::Element<'a, M> =
                    sundae::widget::button(sundae::widget::text("banner"))
                        .on_press(M::from(Message::SetBanner("from-view".to_owned())))
                        .into();
                sundae::widget::column([lead, status, action, outlet])
                    .spacing(8)
                    .into()
            }
            pub fn subscriptions(
                _layout: &Shell,
                session: super::session::View<'_>,
            ) -> sundae::Subscription<Message> {
                let _ = session.is_signed_in();
                sundae::Subscription::none()
            }
        }
    }

    pub mod users {
        use super::Cmd;
        use sundae::{LayoutOwner, View};

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Layout {
            pub user_id: u64,
            pub shell_banner_at_mount: String,
        }

        pub struct UsersView<'a> {
            state: &'a Layout,
        }

        impl UsersView<'_> {
            pub fn user_id(&self) -> u64 {
                self.state.user_id
            }
        }

        impl LayoutOwner for Layout {
            type Message = Message;
            type View<'a> = UsersView<'a>;

            fn view<'a>(state: &'a Self) -> Self::View<'a> {
                UsersView { state }
            }
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Refresh,
        }

        #[sundae::layout]
        impl Layout {
            pub fn init(
                id: super::Path<super::UserId>,
                shell: super::Scope<'_, super::shell::Shell>,
            ) -> (Layout, Cmd<Message>) {
                (
                    Layout {
                        user_id: id.get().0,
                        shell_banner_at_mount: shell.view().banner().to_owned(),
                    },
                    Cmd::none(),
                )
            }

            pub fn update(
                state: &mut Layout,
                message: Message,
                shell: super::Scope<'_, super::shell::Shell>,
            ) -> Cmd<Message> {
                let Message::Refresh = message;
                state.shell_banner_at_mount = shell.view().banner().to_owned();
                Cmd::none()
            }

            pub fn view<M>(
                layout: &Layout,
                id: super::Path<super::UserId>,
                shell: super::Scope<'_, super::shell::Shell>,
                outlet: View<M>,
            ) -> View<M>
            where
                M: From<Message> + Clone + 'static,
            {
                let heading = format!(
                    "users:{}:{}:{}",
                    layout.user_id,
                    id.get().0,
                    shell.view().banner()
                );
                let lead: View<M> = sundae::widget::text(heading).into();
                let action: View<M> = sundae::widget::button(sundae::widget::text("refresh"))
                    .on_press(M::from(Message::Refresh))
                    .into();
                sundae::widget::column([lead, action, outlet])
                    .spacing(8)
                    .into()
            }
            pub fn subscriptions(
                _layout: &Layout,
                id: super::Path<super::UserId>,
                shell: super::Scope<'_, super::shell::Shell>,
            ) -> sundae::Subscription<Message> {
                let _ = (id.get().0, shell.view().banner().len());
                sundae::Subscription::none()
            }
        }
    }

    pub mod home {
        use super::Cmd;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page {
            pub clicks: u32,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Clicked,
            OpenAdmin,
            Back,
            Forward,
            SignInAndOpenAdmin,
            OpenPosts { id: super::UserId },
            OpenFiles,
        }

        #[sundae::page]
        impl Page {
            pub fn init(session: super::session::View<'_>) -> (Page, Cmd<Message>) {
                let _ = session.is_signed_in();
                (Page::default(), Cmd::none())
            }

            pub fn update(
                state: &mut Page,
                message: Message,
                session: super::session::View<'_>,
            ) -> Cmd<Message> {
                match message {
                    Message::Clicked => {
                        state.clicks += if session.is_signed_in() { 2 } else { 1 };
                        Cmd::none()
                    }
                    Message::OpenAdmin => Cmd::push(super::Route::AdminPage),
                    Message::Back => Cmd::back(),
                    Message::Forward => Cmd::forward(),
                    Message::SignInAndOpenAdmin => Cmd::batch([
                        Cmd::send(super::state::Message::Session(
                            super::session::Message::SignIn(9),
                        )),
                        Cmd::push(super::Route::AdminPage),
                    ]),
                    Message::OpenPosts { id } => Cmd::push(super::Route::UserPostsPage { id }),
                    Message::OpenFiles => Cmd::push(super::Route::FilesPage {
                        rest: sneaky_tail(),
                    }),
                }
            }

            pub fn view(page: &Page, session: super::session::View<'_>) -> sundae::View<Message> {
                let label = format!(
                    "home clicks={} signed={}",
                    page.clicks,
                    session.is_signed_in()
                );
                let lead: sundae::View<Message> = sundae::widget::text(label).into();
                let action: sundae::View<Message> =
                    sundae::widget::button(sundae::widget::text("click"))
                        .on_press(Message::Clicked)
                        .into();
                sundae::widget::column([lead, action]).spacing(8).into()
            }
            pub fn subscriptions(
                _page: &Page,
                session: super::session::View<'_>,
            ) -> sundae::Subscription<Message> {
                let _ = session.is_signed_in();
                sundae::Subscription::none()
            }
        }

        fn sneaky_tail() -> super::PathTail {
            super::PathTail::parse("docs/a.md").expect("valid tail")
        }
    }

    pub mod admin {
        use super::Cmd;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            SignOut,
        }

        #[sundae::page]
        impl Page {
            pub fn init() -> (Page, Cmd<Message>) {
                (Page, Cmd::none())
            }

            pub fn update(
                state: &mut Page,
                _message: Message,
                _session: super::session::View<'_>,
            ) -> Cmd<Message> {
                let _ = state;
                Cmd::none()
            }

            pub fn view(page: &Page, session: super::session::View<'_>) -> sundae::View<Message> {
                let _ = page;
                sundae::widget::text(format!("admin signed={}", session.is_signed_in())).into()
            }
            pub fn subscriptions(
                _page: &Page,
                session: super::session::View<'_>,
            ) -> sundae::Subscription<Message> {
                let _ = session.is_signed_in();
                sundae::Subscription::none()
            }
        }
    }

    pub mod login {
        use super::Cmd;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Page {
            pub signed_in_at_mount: bool,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            SignOut,
        }

        #[sundae::page]
        impl Page {
            pub fn init(session: super::session::View<'_>) -> (Page, Cmd<Message>) {
                (
                    Page {
                        signed_in_at_mount: session.is_signed_in(),
                    },
                    Cmd::none(),
                )
            }

            pub fn update(
                state: &mut Page,
                message: Message,
                _session: super::session::View<'_>,
            ) -> Cmd<Message> {
                let Message::SignOut = message;
                state.signed_in_at_mount = false;
                Cmd::none()
            }

            pub fn view(page: &Page, session: super::session::View<'_>) -> sundae::View<Message> {
                sundae::widget::text(format!(
                    "login mounted={} signed={}",
                    page.signed_in_at_mount,
                    session.is_signed_in()
                ))
                .into()
            }
            pub fn subscriptions(
                _page: &Page,
                session: super::session::View<'_>,
            ) -> sundae::Subscription<Message> {
                let _ = session.is_signed_in();
                sundae::Subscription::none()
            }
        }
    }

    pub mod user_posts {
        use super::Cmd;
        use sundae::{NavTarget, Path, Query, RouteInfo, Scope};

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Page {
            pub user_id: u64,
            pub label: String,
            pub clicks: u32,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Refresh,
            SetBanner(String),
            Increment,
            Back,
            Forward,
            ChangeQuery,
        }

        #[sundae::page]
        impl Page {
            pub fn init(
                id: Path<super::UserId>,
                query: Query<super::SearchQuery>,
                info: RouteInfo<'_>,
                shell: Scope<'_, super::shell::Shell>,
                users: Scope<'_, super::users::Layout>,
                session: super::session::View<'_>,
            ) -> (Page, Cmd<Message>) {
                let query_tab = match query.as_ref() {
                    Ok(query) => query.tab.as_str(),
                    Err(_) => "invalid",
                };
                let label = format!(
                    "user={} query={} path={} fragment={} shell={} users={} signed={}",
                    id.get().0,
                    query_tab,
                    info.path,
                    info.fragment.unwrap_or("none"),
                    shell.view().banner(),
                    users.view().user_id(),
                    session.is_signed_in(),
                );
                (
                    Page {
                        user_id: id.get().0,
                        label,
                        clicks: 0,
                    },
                    Cmd::none(),
                )
            }

            pub fn update(
                state: &mut Page,
                message: Message,
                shell: Scope<'_, super::shell::Shell>,
                users: Scope<'_, super::users::Layout>,
            ) -> Cmd<Message> {
                match message {
                    Message::Refresh => {
                        state.clicks += 1;
                    }
                    Message::SetBanner(banner) => {
                        return shell.send(super::shell::Message::SetBanner(banner));
                    }
                    Message::Increment => {
                        state.clicks += 1;
                        return users.send(super::users::Message::Refresh);
                    }
                    Message::Back => return Cmd::back(),
                    Message::Forward => return Cmd::forward(),
                    Message::ChangeQuery => {
                        return Cmd::push_to(
                            NavTarget::new(super::Route::UserPostsPage {
                                id: super::UserId(state.user_id),
                            })
                            .with_param("tab", "changed")
                            .with_fragment("bottom"),
                        );
                    }
                }
                Cmd::none()
            }

            pub fn view(
                page: &Page,
                id: Path<super::UserId>,
                query: Query<super::SearchQuery>,
                info: RouteInfo<'_>,
                shell: Scope<'_, super::shell::Shell>,
                users: Scope<'_, super::users::Layout>,
                session: super::session::View<'_>,
            ) -> sundae::View<Message> {
                let query_tab = match query.as_ref() {
                    Ok(query) => query.tab.as_str(),
                    Err(_) => "invalid",
                };
                let label = format!(
                    "{} id={} q={} info={} shell={} users={} signed={}",
                    page.label,
                    id.get().0,
                    query_tab,
                    info.path,
                    shell.view().banner(),
                    users.view().user_id(),
                    session.is_signed_in()
                );
                let lead: sundae::View<Message> = sundae::widget::text(label).into();
                let action: sundae::View<Message> =
                    sundae::widget::button(sundae::widget::text("refresh"))
                        .on_press(Message::Refresh)
                        .into();
                sundae::widget::column([lead, action]).spacing(8).into()
            }
            pub fn subscriptions(
                _page: &Page,
                id: Path<super::UserId>,
                query: Query<super::SearchQuery>,
                shell: Scope<'_, super::shell::Shell>,
            ) -> sundae::Subscription<Message> {
                let _ = (
                    id.get().0,
                    query.as_ref().is_ok(),
                    shell.view().banner().len(),
                );
                sundae::Subscription::none()
            }
        }
    }

    pub mod init_page {
        use super::Cmd;
        use sundae::{Task, View};

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Noop,
        }

        #[sundae::page]
        impl Page {
            pub fn init() -> (Page, Cmd<Message>) {
                (
                    Page,
                    Cmd::batch([
                        Cmd::send(super::state::Message::Session(
                            super::session::Message::SignIn(42),
                        )),
                        Cmd::push(super::Route::UserPostsPage {
                            id: super::UserId(42),
                        }),
                        Cmd::task(Task::done(Message::Noop)),
                    ]),
                )
            }

            pub fn update(state: &mut Page, _message: Message) -> Cmd<Message> {
                let _ = state;
                Cmd::none()
            }

            pub fn view(page: &Page) -> View<Message> {
                let _ = page;
                sundae::widget::text("init").into()
            }

            pub fn subscriptions(_page: &Page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
        }
    }

    pub mod denied {
        use super::Cmd;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Noop,
        }

        #[sundae::page]
        impl Page {
            pub fn init() -> (Page, Cmd<Message>) {
                (Page, Cmd::none())
            }

            pub fn update(state: &mut Page, _message: Message) -> Cmd<Message> {
                let _ = state;
                Cmd::none()
            }

            pub fn view(page: &Page) -> sundae::View<Message> {
                let _ = page;
                sundae::widget::text("denied").into()
            }
            pub fn subscriptions(_page: &Page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
        }
    }

    pub mod loops {
        use super::Cmd;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Noop,
        }

        #[sundae::page]
        impl Page {
            pub fn init() -> (Page, Cmd<Message>) {
                (Page, Cmd::none())
            }

            pub fn update(state: &mut Page, _message: Message) -> Cmd<Message> {
                let _ = state;
                Cmd::none()
            }

            pub fn view(page: &Page) -> sundae::View<Message> {
                let _ = page;
                sundae::widget::text("loop").into()
            }
            pub fn subscriptions(_page: &Page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
        }
    }

    pub mod files {
        use super::Cmd;
        use sundae::PathTail;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Page {
            pub tail: String,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Noop,
        }

        #[sundae::page]
        impl Page {
            pub fn init(rest: PathTail) -> (Page, Cmd<Message>) {
                (
                    Page {
                        tail: rest.as_str().to_owned(),
                    },
                    Cmd::none(),
                )
            }

            pub fn update(state: &mut Page, _message: Message, rest: PathTail) -> Cmd<Message> {
                state.tail = rest.as_str().to_owned();
                Cmd::none()
            }

            pub fn view(page: &Page, rest: PathTail) -> sundae::View<Message> {
                sundae::widget::text(format!("{}:{}", page.tail, rest.as_str())).into()
            }
            pub fn subscriptions(_page: &Page, rest: PathTail) -> sundae::Subscription<Message> {
                let _ = rest.as_str();
                sundae::Subscription::none()
            }
        }
    }

    pub fn require_signed_in(session: session::View<'_>) -> Guard<super::Route> {
        if session.is_signed_in() {
            Guard::Allow
        } else {
            Guard::Redirect(Route::LoginPage)
        }
    }

    pub fn deny() -> Guard<super::Route> {
        Guard::NotFound
    }

    pub fn always_redirect() -> Guard<super::Route> {
        Guard::Redirect(Route::LoopsPage)
    }

    pub fn require_self(
        session: session::View<'_>,
        id: super::Path<super::UserId>,
    ) -> Guard<super::Route> {
        if session.user() == Some(id.get().0) {
            Guard::Allow
        } else {
            Guard::NotFound
        }
    }

    sundae::routes! {
        root state {
            layout shell::Shell {
                "/" => home::Page,
                "/admin" [guard = require_signed_in] {
                    "/" => admin::Page,
                }
                "/login" => login::Page,
                "/users/{id}" (id: super::UserId) {
                    layout users::Layout {
                        "/posts" [guard = require_self] => user_posts::Page,
                    }
                }
                "/files/{*rest}" => files::Page,
                "/init-effects" => init_page::Page,
                "/denied" [guard = deny] => denied::Page,
                "/loop" [guard = always_redirect] => loops::Page,
            }
        }
    }
}

use app::__sundae::{AppUpstream, RootMessage, ShellNodeMessage, UsersLayoutNodeMessage};
use app::{
    App, AppMessage, Route, Shared, admin, denied, files, home, login, loops, session, shell,
    state, user_posts, users,
};

fn message_route() -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::Clicked))
}

fn open_admin_message() -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(
        home::Message::SignInAndOpenAdmin,
    ))
}

fn open_admin_without_signin_message() -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::OpenAdmin))
}

fn back_message() -> RootMessage {
    posts_message(user_posts::Message::Back)
}

fn forward_message() -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::Forward))
}

fn open_posts_message(id: u64) -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::OpenPosts {
        id: UserId(id),
    }))
}

fn open_files_message() -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::OpenFiles))
}

fn posts_message(message: user_posts::Message) -> RootMessage {
    RootMessage::Shell(ShellNodeMessage::UsersLayout(
        UsersLayoutNodeMessage::UserPostsPage(message),
    ))
}

#[test]
fn generated_app_mounts_layouts_pages_and_resolves_extractors() {
    let mut app = App::new(Shared::default());
    app.update(state::Message::Session(session::Message::SignIn(7)))
        .unwrap();
    app.visit("/users/7/posts?tab=posts&page=2#top").unwrap();

    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(7) }));
    assert!(app.view().is_some());
    assert_eq!(app.layout_ids().len(), 2);
    let shell_state = app.layout_shell().expect("shell mounted");
    assert_eq!(shell_state.banner, "signed-in");
    let users_state = app.layout_users_layout().expect("users layout mounted");
    assert_eq!(users_state.user_id, 7);
    assert_eq!(users_state.shell_banner_at_mount, "signed-in");
    let page_label = app
        .page_user_posts_page()
        .expect("page mounted")
        .label
        .clone();
    assert_eq!(app.page_user_posts_page().unwrap().user_id, 7);
    assert!(
        page_label.contains("user=7 query=posts path=/users/7/posts fragment=top"),
        "{page_label}"
    );
    assert!(page_label.contains("shell=signed-in users=7 signed=true"));

    // Query-only navigation keeps the page, layouts, and all instance ids.
    let page_id = app.page_id().unwrap();
    let layout_ids = app.layout_ids();
    app.visit("/users/7/posts?tab=other").unwrap();
    assert_eq!(app.page_id(), Some(page_id));
    assert_eq!(app.layout_ids(), layout_ids);
    assert_eq!(app.page_user_posts_page().unwrap().label, page_label);

    // Capture change remounts the user layout and the page, keeping shell.
    app.update(state::Message::Session(session::Message::SignIn(8)))
        .unwrap();
    app.visit("/users/8/posts").unwrap();
    assert_eq!(app.layout_ids().len(), 2);
    assert_eq!(app.layout_ids()[0], layout_ids[0]);
    assert_ne!(app.layout_ids()[1], layout_ids[1]);
    assert_ne!(app.page_id(), Some(page_id));
    assert_eq!(app.page_user_posts_page().unwrap().user_id, 8);

    // Leaving users unmounts the users layout but keeps shell.
    app.visit("/").unwrap();
    assert_eq!(app.layout_ids().len(), 1);
    assert_eq!(app.layout_ids()[0], layout_ids[0]);
    assert!(app.layout_users_layout().is_none());
    assert!(app.page_user_posts_page().is_none());
    assert!(app.page_home_page().is_some());
}

#[test]
fn generated_app_push_to_sets_query_and_fragment_without_remounting() {
    let mut app = App::new(Shared::default());
    let mut history = MemoryHistory::new("/");
    app.update(state::Message::Session(session::Message::SignIn(7)))
        .unwrap();
    app.visit("/users/7/posts?tab=posts&page=2#top").unwrap();
    app.flush_history(&mut history);

    let page_id = app.page_id().unwrap();
    let layout_ids = app.layout_ids();
    let effects = app
        .update(posts_message(user_posts::Message::ChangeQuery))
        .unwrap();
    assert_eq!(
        effects.history_action(),
        Some(&HistoryAction::Push(
            "/users/7/posts?tab=changed#bottom".to_owned()
        ))
    );
    app.flush_history(&mut history);
    assert_eq!(history.current_path(), "/users/7/posts?tab=changed#bottom");
    assert_eq!(
        app.location().as_deref(),
        Some("/users/7/posts?tab=changed#bottom")
    );

    // A query/fragment-only target keeps the page and layouts mounted.
    assert_eq!(app.page_id(), Some(page_id));
    assert_eq!(app.layout_ids(), layout_ids);
    assert_eq!(app.page_user_posts_page().unwrap().user_id, 7);
    assert!(app.view().is_some());
}

#[test]
fn generated_app_handles_guards_redirects_and_not_found() {
    let mut app = App::new(Shared::default());

    app.visit("/admin").unwrap();
    assert_eq!(app.route(), Some(&Route::LoginPage));
    assert!(app.guard_loop().is_none());
    assert!(app.page_login_page().is_some());
    assert!(!app.page_login_page().unwrap().signed_in_at_mount);

    app.visit("/denied").unwrap();
    assert!(app.route().is_none());
    assert!(app.view().is_none());
    assert!(app.page_login_page().is_none());
    assert!(app.layout_ids().is_empty());

    app.visit("/loop").unwrap();
    assert!(app.route().is_none());
    let chain = app.guard_loop().expect("redirect loop recorded");
    assert!(chain.len() > 2);
    assert_eq!(chain[0], Route::LoopsPage);

    assert!(app.visit("/missing").is_err());
    assert!(app.route().is_none());
    assert!(app.layout_ids().is_empty());
    assert!(app.guard_loop().is_none());
}

#[test]
fn generated_app_runs_turns_drains_upstream_and_resolves_navigation_after_state_changes() {
    let mut app = App::new(Shared::default());
    app.visit("/").unwrap();

    // A page update sends a domain message and a navigation intent in one
    // command. The domain updates first; the admin guard then sees the new
    // signed-in state and allows the navigation.
    let effects = app.update(open_admin_message()).unwrap();
    assert_eq!(effects.tasks().units(), 0);
    assert_eq!(app.route(), Some(&Route::AdminPage));
    assert!(app.shared.session.signed_in);
    assert_eq!(app.shared.session.user, Some(9));

    // Page clicks observe the domain state through its extractor.
    app.visit("/").unwrap();
    app.update(message_route()).unwrap();
    assert_eq!(app.page_home_page().unwrap().clicks, 2);
    app.update(RootMessage::Shell(ShellNodeMessage::HomePage(
        home::Message::Clicked,
    )))
    .unwrap();
    assert_eq!(app.page_home_page().unwrap().clicks, 4);
}

#[test]
fn generated_app_lifts_layout_and_domain_upstream_messages() {
    let mut app = App::new(Shared::default());
    app.visit("/").unwrap();
    let effects = app
        .update(state::Message::Session(session::Message::SignIn(11)))
        .unwrap();
    assert_eq!(effects.tasks().units(), 0);
    assert_eq!(app.shared.session.user, Some(11));

    app.visit("/users/11/posts").unwrap();
    // The shell was mounted before sign-in, so its persisted state is kept.
    assert_eq!(app.layout_shell().unwrap().banner, "guest");
    let page_id = app.page_id().unwrap();

    // Page sends a message to its ancestor layout through Scope::send.
    app.update(posts_message(user_posts::Message::SetBanner(
        "hello".to_owned(),
    )))
    .unwrap();
    assert_eq!(app.layout_shell().unwrap().banner, "hello");
    assert_eq!(app.page_id(), Some(page_id));

    // Page sends to an ancestor layout and the layout updates in the same turn.
    app.update(posts_message(user_posts::Message::Increment))
        .unwrap();
    assert_eq!(app.page_user_posts_page().unwrap().clicks, 1);
    assert_eq!(
        app.layout_users_layout().unwrap().shell_banner_at_mount,
        "hello"
    );
}

#[test]
fn generated_app_handles_path_tail_and_navigation_from_page_commands() {
    let mut app = App::new(Shared::default());
    app.visit("/").unwrap();
    app.update(state::Message::Session(session::Message::SignIn(5)))
        .unwrap();

    app.update(open_posts_message(5)).unwrap();
    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(5) }));

    app.visit("/files/docs/getting-started.md").unwrap();
    assert_eq!(
        app.page_files_page().unwrap().tail,
        "docs/getting-started.md"
    );

    // Invalid capture or malformed path resolves to not-found without mounting.
    assert!(app.visit("/users/not-a-number/posts").is_err());
    assert!(app.route().is_none());
    assert!(app.layout_ids().is_empty());

    app.visit("/").unwrap();
    app.update(open_files_message()).unwrap();
    assert_eq!(
        app.route(),
        Some(&Route::FilesPage {
            rest: PathTail::parse("docs/a.md").unwrap(),
        })
    );
}

#[test]
fn generated_upstream_names_identify_target_owners() {
    assert_eq!(
        AppUpstream::UsersLayout(users::Message::Refresh).target_name(),
        "users::Layout"
    );
    assert_eq!(
        AppUpstream::Shell(shell::Message::SetBanner("x".to_owned())).target_name(),
        "shell::Shell"
    );
    assert_eq!(
        AppUpstream::Shared(state::Message::Session(session::Message::SignOut)).target_name(),
        "state"
    );
}

#[test]
fn generated_app_reports_task_units_from_init_and_supports_run_turn() {
    let mut app = App::new(Shared::default());
    app.visit("/").unwrap();
    let pending = app.take_pending_tasks();
    assert_eq!(pending.units(), 0);

    let effects = run_turn(&mut app, AppMessage::from(message_route())).unwrap();
    assert_eq!(effects.tasks().units(), 0);
    assert_eq!(app.page_home_page().unwrap().clicks, 1);
}

// Compile-time checks for the generated public surface.
#[allow(dead_code)]
fn assert_generated_surface_names() {
    let _ = std::any::type_name::<App>();
    let _ = std::any::type_name::<AppMessage>();
    let _ = std::any::type_name::<state::Message>();
    let _ = std::any::type_name::<RootMessage>();
    let _ = std::any::type_name::<Route>();
    let _: fn(&Shared) = |shared| {
        let _ = &shared.session;
    };
    let _: Option<Query<SearchQuery>> = None;
    let _: Option<RouteInfo<'static>> = None;
    let _: Option<Scope<'static, shell::Shell>> = None;
    let _: Option<sundae::Guard<Route>> = None;
    let _: Option<app::Cmd<AppMessage>> = None;
    let _: Option<Task<AppMessage>> = None;
    let _: Option<fn(Path<u64>)> = None;
    let _: Option<fn(login::Message)> = None;
    let _: Option<fn(denied::Message)> = None;
    let _: Option<fn(loops::Message)> = None;
    let _: Option<fn(files::Message)> = None;
    let _: Option<fn(admin::Page)> = None;
    let _ = std::any::type_name::<session::View<'static>>();
}

mod bare {
    #![allow(dead_code)]

    pub mod state {
        use super::Cmd;

        pub type State = super::Shared;

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {}

        pub fn update(_state: &mut State, message: Message) -> Cmd<Message> {
            match message {}
        }

        pub fn subscriptions(_state: &State) -> sundae::Subscription<Message> {
            sundae::Subscription::none()
        }
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Shared {
        pub title: String,
    }

    pub mod home {
        use super::Cmd;

        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Page {
            pub clicks: u32,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Clicked,
        }

        #[sundae::page]
        impl Page {
            pub fn init() -> (Page, Cmd<Message>) {
                (Page::default(), Cmd::none())
            }

            pub fn update(state: &mut Page, message: Message) -> Cmd<Message> {
                let Message::Clicked = message;
                state.clicks += 1;
                Cmd::none()
            }

            pub fn view(page: &Page) -> sundae::View<Message> {
                sundae::widget::text(format!("bare clicks={}", page.clicks)).into()
            }
            pub fn subscriptions(_page: &Page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
        }
    }

    pub mod teams {
        use super::Cmd;
        use sundae::{Path, RouteInfo};

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Page {
            pub label: String,
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Noop,
        }

        #[sundae::page]
        impl Page {
            pub fn init(
                params: Path<(String, u64)>,
                info: RouteInfo<'_>,
                shared: super::shared::View<'_>,
            ) -> (Page, Cmd<Message>) {
                let (team, member) = params.get();
                (
                    Page {
                        label: format!(
                            "team={team} member={member} path={} title={}",
                            info.path,
                            shared.title()
                        ),
                    },
                    Cmd::none(),
                )
            }

            pub fn update(state: &mut Page, _message: Message) -> Cmd<Message> {
                let _ = state;
                Cmd::none()
            }

            pub fn view<'a>(
                page: &'a Page,
                params: Path<(String, u64)>,
                info: RouteInfo<'a>,
                shared: super::shared::View<'a>,
            ) -> sundae::Element<'a, Message> {
                let (team, member) = params.get();
                let lead: sundae::Element<'a, Message> =
                    sundae::widget::text(format!("{} team={team} member={member}", page.label))
                        .into();
                let title: sundae::Element<'a, Message> =
                    sundae::widget::text(shared.title()).into();
                let path: sundae::Element<'a, Message> = sundae::widget::text(info.path).into();
                sundae::widget::column([lead, title, path])
                    .spacing(8)
                    .into()
            }
            pub fn subscriptions(
                _page: &Page,
                params: Path<(String, u64)>,
                shared: super::shared::View<'_>,
            ) -> sundae::Subscription<Message> {
                let _ = (params.get().0.len(), shared.title().len());
                sundae::Subscription::none()
            }
        }
    }

    pub mod shared {
        use sundae::FromRef;

        #[derive(Clone, Copy)]
        pub struct View<'a>(&'a super::Shared);

        impl<'a> View<'a> {
            pub fn title(&self) -> &'a str {
                &self.0.title
            }
        }

        impl<'a> FromRef<'a> for View<'a> {
            type Source = super::Shared;

            fn from_ref(shared: &'a super::Shared) -> Self {
                Self(shared)
            }
        }
    }

    sundae::routes! {
        root state {
            "/" => home::Page,
            "/teams/{team}" (team: String) {
                "/{member}" (member: u64) => teams::Page,
            }
        }
    }

    pub fn visit_and_check() -> String {
        let mut app = App::new(Shared {
            title: "bare".to_owned(),
        });
        app.visit("/").unwrap();
        assert!(app.view().is_some());
        app.update(__sundae::RootMessage::HomePage(home::Message::Clicked))
            .unwrap();
        assert_eq!(app.page_home_page().unwrap().clicks, 1);
        app.visit("/teams/core/42").unwrap();
        assert!(app.view().is_some());
        app.page_teams_page().unwrap().label.clone()
    }
}

#[test]
fn bare_shared_app_without_layouts_or_domains_generates_and_runs() {
    assert_eq!(
        bare::visit_and_check(),
        "team=core member=42 path=/teams/core/42 title=bare"
    );
}

#[test]
fn generated_app_flushes_resolved_history_actions_and_handles_back_forward_events() {
    let mut app = App::new(Shared::default());
    let mut history = MemoryHistory::new("/");
    app.visit(&history.current_path()).unwrap();

    app.update_with_history(
        &mut history,
        state::Message::Session(session::Message::SignIn(7)),
    )
    .unwrap();
    assert!(app.pending_history_action().is_none());
    assert_eq!(history.current_path(), "/");

    app.update_with_history(&mut history, open_posts_message(7))
        .unwrap();
    assert_eq!(history.current_path(), "/users/7/posts");
    assert_eq!(history.entries(), ["/", "/users/7/posts"]);
    assert!(app.pending_history_action().is_none());

    // Back/Forward ask the history to move; state changes only when the
    // resulting history event is delivered.
    app.update_with_history(&mut history, back_message())
        .unwrap();
    assert_eq!(history.cursor(), 0);
    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(7) }));
    let events = history.take_events();
    assert_eq!(events.len(), 1);
    app.handle_history_event(&events[0]);
    assert_eq!(app.route(), Some(&Route::HomePage));
    assert_eq!(app.location().as_deref(), Some("/"));

    app.update_with_history(&mut history, forward_message())
        .unwrap();
    assert_eq!(history.cursor(), 1);
    let events = history.take_events();
    assert_eq!(events.len(), 1);
    app.handle_history_event(&events[0]);
    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(7) }));
    assert_eq!(app.location().as_deref(), Some("/users/7/posts"));
}

#[test]
fn generated_app_replaces_history_for_guard_redirects_and_exposes_pending_action() {
    let mut app = App::new(Shared::default());
    let mut history = MemoryHistory::new("/");
    app.visit("/").unwrap();

    // Opening /admin while signed out redirects to /login as a replace, so
    // the denied location never enters the history stack.
    app.update_with_history(&mut history, open_admin_without_signin_message())
        .unwrap();
    assert_eq!(app.route(), Some(&Route::LoginPage));
    assert_eq!(history.entries(), ["/login"]);
    assert_eq!(history.cursor(), 0);

    // A plain update records the action for an explicit flush.
    app.update_with_history(
        &mut history,
        state::Message::Session(session::Message::SignIn(3)),
    )
    .unwrap();
    app.visit("/").unwrap();
    let effects = app.update(open_admin_message()).unwrap();
    assert_eq!(
        effects.history_action(),
        Some(&HistoryAction::Push("/admin".to_owned()))
    );
    assert_eq!(
        app.pending_history_action(),
        Some(&HistoryAction::Push("/admin".to_owned()))
    );
    assert_eq!(history.entries(), ["/login"]);
    app.flush_history(&mut history);
    assert_eq!(history.current_path(), "/admin");
    assert_eq!(history.entries(), ["/login", "/admin"]);
    assert!(app.pending_history_action().is_none());
}

#[test]
fn generated_app_navigate_activates_links_through_guards_before_updating_history() {
    let mut app = App::new(Shared::default());
    let mut history = MemoryHistory::new("/");
    app.visit("/").unwrap();

    app.navigate(&mut history, "/admin").unwrap();
    assert_eq!(app.route(), Some(&Route::LoginPage));
    assert_eq!(history.entries(), ["/login"]);
    assert_eq!(history.cursor(), 0);

    app.update_with_history(
        &mut history,
        state::Message::Session(session::Message::SignIn(7)),
    )
    .unwrap();
    app.navigate(&mut history, "/users/7/posts?tab=posts#top")
        .unwrap();
    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(7) }));
    assert_eq!(history.current_path(), "/users/7/posts?tab=posts#top");
    assert_eq!(history.entries().len(), 2);

    // Unknown targets still move the history to the normalized location and
    // resolve the app to not-found.
    assert!(app.navigate(&mut history, "/missing").is_err());
    assert!(app.route().is_none());
    assert_eq!(history.current_path(), "/missing");
}

#[test]
fn generated_init_commands_process_upstream_navigation_and_tasks() {
    let mut app = App::new(Shared::default());
    app.visit("/init-effects").unwrap();

    assert_eq!(app.route(), Some(&Route::UserPostsPage { id: UserId(42) }));
    assert_eq!(app.shared.session.user, Some(42));
    assert!(app.shared.session.signed_in);
    assert_eq!(app.layout_ids().len(), 2);
    assert!(
        app.pending_history_action().is_some(),
        "init navigation should record a history action"
    );
    assert_eq!(
        app.pending_history_action(),
        Some(&HistoryAction::Push("/users/42/posts".to_owned()))
    );
    assert!(app.take_pending_tasks().units() > 0);
}

#[test]
fn generated_app_implements_hosted_app_lifecycle() {
    let mut app = <App as sundae::HostedApp>::create();

    <App as sundae::HostedApp>::visit(&mut app, "/");
    assert_eq!(app.location().as_deref(), Some("/"));
    assert!(<App as sundae::HostedApp>::view(&app).is_some());
    assert_eq!(
        <App as sundae::HostedApp>::take_pending_tasks(&mut app).units(),
        0
    );

    let effects =
        <App as sundae::HostedApp>::update_with_effects(&mut app, message_route().into()).unwrap();
    let (_task, _subscriptions) = effects.into_parts();
    assert_eq!(app.page_home_page().unwrap().clicks, 1);

    let mut history = MemoryHistory::new("/");
    <App as sundae::HostedApp>::flush_history(&mut app, &mut history);
    <App as sundae::HostedApp>::handle_history_event(
        &mut app,
        &sundae::HistoryEvent {
            location: "/login".to_owned(),
        },
    );
    assert_eq!(app.route(), Some(&Route::LoginPage));
}
