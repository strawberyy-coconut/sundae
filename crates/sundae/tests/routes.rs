use std::fmt;

use sundae::__private::AppRoute;
use sundae::{Capture, MatchError, PathError, PathTail, plan_transition};

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct UserId(pub u64);

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

mod app {
    #![allow(dead_code)]

    use super::UserId;

    macro_rules! page_impl {
        ($page:ty, $cmd:ident) => {
            pub fn view(_state: &$page) -> sundae::View<Message> {
                sundae::widget::text("").into()
            }
            pub fn subscriptions(_state: &$page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
            pub fn update(_state: &mut $page, _message: Message) -> $cmd<Message> {
                $cmd::none()
            }
        };
    }

    macro_rules! layout_impl {
        ($layout:ty, $ctor:expr, $cmd:ident) => {
            impl sundae::LayoutOwner for $layout {
                type Message = Message;
                type View<'a> = ();
                fn view<'a>(_state: &'a Self) -> Self::View<'a> {}
            }
            pub fn init() -> ($layout, $cmd<Message>) {
                ($ctor, $cmd::none())
            }
            pub fn update(_state: &mut $layout, _message: Message) -> $cmd<Message> {
                $cmd::none()
            }
            pub fn subscriptions(_state: &$layout) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
            pub fn view<M: From<Message> + Clone + 'static>(
                _state: &$layout,
                outlet: sundae::View<M>,
            ) -> sundae::View<M> {
                outlet
            }
        };
    }

    pub mod shell {
        use super::Cmd;
        pub struct Shell;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            ToggleSidebar,
        }
        layout_impl!(Shell, Shell, Cmd);
    }

    pub mod home {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Clicked,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    pub mod users {
        use super::Cmd;
        pub struct Layout;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Expand,
            View,
            Open,
        }
        layout_impl!(Layout, Layout, Cmd);
        pub fn require_authenticated() -> sundae::Guard<super::Route> {
            sundae::Guard::Allow
        }

        pub mod index {
            use super::super::Cmd;
            pub struct Index;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                View,
            }
            page_impl!(Index, Cmd);
            pub fn init() -> (Index, Cmd<Message>) {
                (Index, Cmd::none())
            }
        }

        pub mod about {
            use super::super::Cmd;
            pub struct About;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Open,
            }
            page_impl!(About, Cmd);
            pub fn init() -> (About, Cmd<Message>) {
                (About, Cmd::none())
            }
        }
    }

    pub mod user_tabs {
        use super::Cmd;
        pub struct Layout;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Select,
        }
        layout_impl!(Layout, Layout, Cmd);

        pub mod overview {
            use super::super::Cmd;
            pub struct Overview;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Select,
            }
            page_impl!(Overview, Cmd);
            pub fn init() -> (Overview, Cmd<Message>) {
                (Overview, Cmd::none())
            }
        }

        pub mod posts {
            use super::super::Cmd;
            pub struct Posts;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Publish,
            }
            page_impl!(Posts, Cmd);
            pub fn init() -> (Posts, Cmd<Message>) {
                (Posts, Cmd::none())
            }
        }

        pub mod settings {
            use super::super::Cmd;
            pub struct Settings;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Save,
            }
            page_impl!(Settings, Cmd);
            pub fn init() -> (Settings, Cmd<Message>) {
                (Settings, Cmd::none())
            }
        }
    }

    pub mod user_billing {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Pay,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    pub mod auth {
        use super::Cmd;
        pub struct Layout;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Close,
        }
        layout_impl!(Layout, Layout, Cmd);
        pub fn require_signed_out() -> sundae::Guard<super::Route> {
            sundae::Guard::Allow
        }

        pub mod login {
            use super::super::Cmd;
            pub struct Login;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Submit,
            }
            page_impl!(Login, Cmd);
            pub fn init() -> (Login, Cmd<Message>) {
                (Login, Cmd::none())
            }
        }

        pub mod register {
            use super::super::Cmd;
            pub struct Register;
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub enum Message {
                Register,
            }
            page_impl!(Register, Cmd);
            pub fn init() -> (Register, Cmd<Message>) {
                (Register, Cmd::none())
            }
        }
    }

    pub mod files {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            Refresh,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    pub fn require_self() -> sundae::Guard<super::Route> {
        sundae::Guard::Allow
    }

    sundae::routes! {
        layout shell::Shell {
            "/" => home::Page,
            "/users" [guard = users::require_authenticated] {
                layout users::Layout {
                    "/" => users::index::Index,
                    "/{id}" (id: UserId) {
                        layout user_tabs::Layout {
                            "/" => user_tabs::overview::Overview,
                            "/posts" => user_tabs::posts::Posts,
                            "/settings" [guard = require_self] => user_tabs::settings::Settings,
                        }
                        "/billing" => user_billing::Page,
                    }
                }
                "/about" => users::about::About,
            }
            layout auth::Layout [guard = auth::require_signed_out] {
                "/login" => auth::login::Login,
                "/register" => auth::register::Register,
            }
            "/files/{*rest}" => files::Page,
        }
    }
}

mod no_root {
    #![allow(dead_code)]

    macro_rules! page_impl {
        ($page:ty, $cmd:ident) => {
            pub fn view(_state: &$page) -> sundae::View<Message> {
                sundae::widget::text("").into()
            }
            pub fn subscriptions(_state: &$page) -> sundae::Subscription<Message> {
                sundae::Subscription::none()
            }
            pub fn update(_state: &mut $page, _message: Message) -> $cmd<Message> {
                $cmd::none()
            }
        };
    }

    pub mod home {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            A,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    pub mod docs {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            B,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    pub mod guide {
        use super::Cmd;
        pub struct Page;
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            C,
        }
        page_impl!(Page, Cmd);
        pub fn init() -> (Page, Cmd<Message>) {
            (Page, Cmd::none())
        }
    }

    sundae::routes! {
        "/" => home::Page,
        "/docs" {
            "/" => docs::Page,
            "/guide" {
                "/{slug}" (slug: String) => guide::Page,
            }
        }
    }
}

use app::Route;

#[test]
fn generated_route_values_build_paths() {
    assert_eq!(Route::HomePage.path(), "/");
    assert_eq!(Route::UsersIndex.path(), "/users");
    assert_eq!(
        Route::UserTabsOverview { id: UserId(42) }.path(),
        "/users/42"
    );
    assert_eq!(
        Route::UserTabsPosts { id: UserId(42) }.path(),
        "/users/42/posts"
    );
    assert_eq!(
        Route::UserTabsSettings { id: UserId(42) }.path(),
        "/users/42/settings"
    );
    assert_eq!(
        Route::UserBillingPage { id: UserId(42) }.path(),
        "/users/42/billing"
    );
    assert_eq!(Route::UsersAbout.path(), "/users/about");
    assert_eq!(Route::AuthLogin.path(), "/login");
    assert_eq!(Route::AuthRegister.path(), "/register");
    assert_eq!(
        Route::FilesPage {
            rest: PathTail::parse("docs/getting-started.md").unwrap(),
        }
        .path(),
        "/files/docs/getting-started.md"
    );
    assert_eq!(
        no_root::Route::GuidePage {
            slug: "intro".to_owned(),
        }
        .path(),
        "/docs/guide/intro"
    );
}

#[test]
fn generated_router_matches_paths_and_decodes_typed_captures() {
    let routes = app::__sundae::Routes::new();

    assert_eq!(routes.at("/"), Ok(Route::HomePage));
    assert_eq!(routes.at("/users"), Ok(Route::UsersIndex));
    assert_eq!(
        routes.at("/users/42"),
        Ok(Route::UserTabsOverview { id: UserId(42) })
    );
    assert_eq!(
        routes.at("/users/42/posts"),
        Ok(Route::UserTabsPosts { id: UserId(42) })
    );
    assert_eq!(
        routes.at("/users/42/settings?tab=account#security"),
        Ok(Route::UserTabsSettings { id: UserId(42) })
    );
    assert_eq!(
        routes.at("/users/42/billing"),
        Ok(Route::UserBillingPage { id: UserId(42) })
    );
    // Static segments shadow captures.
    assert_eq!(routes.at("/users/about"), Ok(Route::UsersAbout));
    assert_eq!(routes.at("/login"), Ok(Route::AuthLogin));
    assert_eq!(
        routes.at("/files/docs/getting-started.md?raw=1"),
        Ok(Route::FilesPage {
            rest: PathTail::parse("docs/getting-started.md").unwrap(),
        })
    );
}

#[test]
fn generated_router_distinguishes_not_found_from_invalid_paths() {
    let routes = app::__sundae::Routes::new();

    assert_eq!(routes.at("/missing"), Err(MatchError::NotFound));
    assert_eq!(routes.at("/users/not-a-number"), Err(MatchError::NotFound));
    assert_eq!(
        routes.at("users/42"),
        Err(MatchError::InvalidPath(PathError::MissingLeadingSlash))
    );
    assert_eq!(
        routes.at("/users//42"),
        Err(MatchError::InvalidPath(PathError::DuplicateSeparator))
    );
}

#[test]
fn reversed_paths_round_trip_through_matching() {
    let routes = app::__sundae::Routes::new();
    let values = [
        Route::HomePage,
        Route::UsersIndex,
        Route::UserTabsOverview { id: UserId(7) },
        Route::UserTabsPosts { id: UserId(7) },
        Route::UserTabsSettings { id: UserId(7) },
        Route::UserBillingPage { id: UserId(7) },
        Route::UsersAbout,
        Route::AuthLogin,
        Route::AuthRegister,
        Route::FilesPage {
            rest: PathTail::parse("a/b/c.txt").unwrap(),
        },
    ];

    for value in values {
        let path = value.path();
        assert_eq!(routes.at(&path), Ok(value), "path was {path}");
    }
}

#[test]
fn router_supports_a_table_without_a_root_layout() {
    let routes = no_root::__sundae::Routes::new();

    assert_eq!(routes.at("/"), Ok(no_root::Route::HomePage));
    assert_eq!(routes.at("/docs"), Ok(no_root::Route::DocsPage));
    assert_eq!(
        routes.at("/docs/guide/intro"),
        Ok(no_root::Route::GuidePage {
            slug: "intro".to_owned(),
        })
    );
    assert_eq!(routes.at("/docs/guide"), Err(MatchError::NotFound));
}

#[test]
fn generated_route_guards_include_ancestors_in_order() {
    assert_eq!(Route::HomePage.guards(), &[] as &[&str]);
    assert_eq!(
        Route::UsersIndex.guards(),
        &["users::require_authenticated"]
    );
    assert_eq!(
        Route::UserTabsPosts { id: UserId(1) }.guards(),
        &["users::require_authenticated"]
    );
    assert_eq!(
        Route::UserTabsSettings { id: UserId(1) }.guards(),
        &["users::require_authenticated", "require_self"]
    );
    assert_eq!(
        Route::UsersAbout.guards(),
        &["users::require_authenticated"]
    );
    assert_eq!(Route::AuthLogin.guards(), &["auth::require_signed_out"]);
    assert_eq!(
        Route::FilesPage {
            rest: PathTail::parse("a.md").unwrap(),
        }
        .guards(),
        &[] as &[&str]
    );
}

#[test]
fn generated_instance_chains_follow_the_route_tree() {
    let posts = Route::UserTabsPosts { id: UserId(42) };
    let chain = posts.chain();

    assert_eq!(chain.layouts().len(), 3);
    assert_eq!(chain.layouts()[0].captures(), &[] as &[Capture]);
    assert_eq!(chain.layouts()[1].captures(), &[] as &[Capture]);
    assert_eq!(chain.layouts()[2].captures(), &[Capture::new("id", "42")]);
    assert_eq!(chain.page().captures(), &[Capture::new("id", "42")]);
    assert_ne!(chain.layouts()[0].node(), chain.layouts()[1].node());
    assert_ne!(chain.layouts()[1].node(), chain.layouts()[2].node());
    assert_ne!(chain.layouts()[2].node(), chain.page().node());

    let overview = Route::UserTabsOverview { id: UserId(42) };
    assert_eq!(overview.chain().layouts(), chain.layouts());
    assert_ne!(overview.chain().page().node(), chain.page().node());

    let billing = Route::UserBillingPage { id: UserId(42) }.chain();
    assert_eq!(billing.layouts().len(), 2);
    assert_eq!(billing.layouts(), &chain.layouts()[..2]);
    assert_eq!(billing.page().captures(), &[Capture::new("id", "42")]);

    let about = Route::UsersAbout.chain();
    assert_eq!(about.layouts().len(), 1);
    assert_eq!(about.layouts()[0].node(), chain.layouts()[0].node());
    assert_eq!(about.page().captures(), &[] as &[Capture]);

    let login = Route::AuthLogin.chain();
    assert_eq!(login.layouts().len(), 2);
    assert_eq!(login.layouts()[0], chain.layouts()[0]);
    assert_ne!(login.layouts()[1], chain.layouts()[1]);
    assert_eq!(login.page().captures(), &[] as &[Capture]);

    let files = Route::FilesPage {
        rest: PathTail::parse("a/b.txt").unwrap(),
    }
    .chain();
    assert_eq!(files.layouts().len(), 1);
    assert_eq!(files.page().captures(), &[Capture::new("rest", "a/b.txt")]);
}

#[test]
fn generated_chains_drive_layout_preservation_plans() {
    let posts = Route::UserTabsPosts { id: UserId(1) }.chain();
    let settings = Route::UserTabsSettings { id: UserId(1) }.chain();
    let other_user = Route::UserTabsPosts { id: UserId(2) }.chain();
    let billing = Route::UserBillingPage { id: UserId(1) }.chain();
    let about = Route::UsersAbout.chain();

    let plan = plan_transition(Some(&posts), &settings);
    assert_eq!(plan.kept_layouts(), 3);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());

    let plan = plan_transition(Some(&posts), &other_user);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 1);
    assert_eq!(plan.mount_layouts().len(), 1);
    assert!(plan.unmount_page());

    let plan = plan_transition(Some(&posts), &billing);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 1);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());

    let plan = plan_transition(Some(&posts), &about);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 2);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());

    let unchanged = plan_transition(Some(&posts), &posts);
    assert!(unchanged.is_noop());
}

#[test]
fn generated_message_wrappers_route_children_to_their_owner() {
    use app::__sundae::{
        AuthLayoutNodeMessage, RootMessage, ShellNodeMessage, UserTabsLayoutNodeMessage,
        UsersLayoutNodeMessage,
    };
    use app::{auth, home, shell, user_tabs, users};

    let home_message = RootMessage::Shell(ShellNodeMessage::HomePage(home::Message::Clicked));
    assert_eq!(home_message.owner_name(), "home::Page");

    let layout_message =
        RootMessage::Shell(ShellNodeMessage::Layout(shell::Message::ToggleSidebar));
    assert_eq!(layout_message.owner_name(), "shell::Shell");

    let posts_message = RootMessage::Shell(ShellNodeMessage::UsersLayout(
        UsersLayoutNodeMessage::UserTabsLayout(UserTabsLayoutNodeMessage::UserTabsPosts(
            user_tabs::posts::Message::Publish,
        )),
    ));
    assert_eq!(posts_message.owner_name(), "user_tabs::posts::Posts");

    let users_layout_own = UsersLayoutNodeMessage::Layout(users::Message::Expand);
    assert_eq!(users_layout_own.owner_name(), "users::Layout");

    let users_index = UsersLayoutNodeMessage::UsersIndex(users::index::Message::View);
    assert_eq!(users_index.owner_name(), "users::index::Index");

    let users_about = ShellNodeMessage::UsersAbout(users::about::Message::Open);
    assert_eq!(users_about.owner_name(), "users::about::About");

    let auth_login = RootMessage::Shell(ShellNodeMessage::AuthLayout(
        AuthLayoutNodeMessage::AuthLogin(auth::login::Message::Submit),
    ));
    assert_eq!(auth_login.owner_name(), "auth::login::Login");

    let converted: ShellNodeMessage = shell::Message::ToggleSidebar.into();
    assert_eq!(converted.owner_name(), "shell::Shell");
}

#[test]
fn guards_are_specialized_to_the_route_type() {
    let guard: sundae::Guard<Route> = sundae::Guard::Allow;
    assert_eq!(guard, sundae::Guard::Allow);
    let redirect: sundae::Guard<Route> = sundae::Guard::Redirect(Route::AuthLogin);
    assert_eq!(redirect, sundae::Guard::Redirect(Route::AuthLogin));
}

#[test]
fn tables_without_a_root_layout_generate_root_message_variants() {
    use no_root::__sundae::RootMessage;
    use no_root::{docs, guide, home};

    let docs_message = RootMessage::DocsPage(docs::Message::B);
    assert_eq!(docs_message.owner_name(), "docs::Page");

    let guide_message = RootMessage::GuidePage(guide::Message::C);
    assert_eq!(guide_message.owner_name(), "guide::Page");

    let home_message = RootMessage::HomePage(home::Message::A);
    assert_eq!(home_message.owner_name(), "home::Page");
}
