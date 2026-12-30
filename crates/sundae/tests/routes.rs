use std::fmt;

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

    pub mod shell {
        pub struct Shell;
        pub enum Message {
            ToggleSidebar,
        }
    }

    pub mod home {
        pub struct Page;
        pub enum Message {
            Clicked,
        }
    }

    pub mod users {
        pub struct Layout;
        pub struct Index;
        pub struct About;
        pub enum Message {
            Expand,
            View,
            Open,
        }
        pub fn require_authenticated() {}
    }

    pub mod user_tabs {
        pub struct Layout;
        pub struct Overview;
        pub struct Posts;
        pub struct Settings;
        pub enum Message {
            Select,
            Overview,
            Publish,
            Save,
        }
    }

    pub mod user_billing {
        pub struct Page;
        pub enum Message {
            Pay,
        }
    }

    pub mod auth {
        pub struct Layout;
        pub struct Login;
        pub struct Register;
        pub enum Message {
            Close,
            Submit,
            Register,
        }
        pub fn require_signed_out() {}
    }

    pub mod files {
        pub struct Page;
        pub enum Message {
            Refresh,
        }
    }

    pub fn require_self() {}

    sundae::routes! {
        layout shell::Shell {
            "/" => home::Page,
            scope "/users" [guard = users::require_authenticated] {
                layout users::Layout {
                    "/" => users::Index,
                    scope "/{id}" params { id: UserId } {
                        layout user_tabs::Layout {
                            "/" => user_tabs::Overview,
                            "/posts" => user_tabs::Posts,
                            "/settings" [guard = require_self] => user_tabs::Settings,
                        }
                        "/billing" => user_billing::Page,
                    }
                }
                "/about" => users::About,
            }
            layout auth::Layout [guard = auth::require_signed_out] {
                "/login" => auth::Login,
                "/register" => auth::Register,
            }
            "/files/{*rest}" => files::Page,
        }
    }
}

mod no_root {
    #![allow(dead_code)]

    pub mod home {
        pub struct Page;
        pub enum Message {
            A,
        }
    }

    pub mod docs {
        pub struct Page;
        pub enum Message {
            B,
        }
    }

    pub mod guide {
        pub struct Page;
        pub enum Message {
            C,
        }
    }

    sundae::routes! {
        "/" => home::Page,
        scope "/docs" {
            "/" => docs::Page,
            scope "/guide" {
                "/{slug}" params { slug: String } => guide::Page,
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
    let routes = app::Routes::new();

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
    let routes = app::Routes::new();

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
    let routes = app::Routes::new();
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
    let routes = no_root::Routes::new();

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
    use app::{
        AuthLayoutNodeMessage, AuthLayoutOutletMessage, RootMessage, ShellNodeMessage,
        ShellOutletMessage, UserTabsLayoutNodeMessage, UserTabsLayoutOutletMessage,
        UsersLayoutNodeMessage, UsersLayoutOutletMessage, auth, home, shell, user_tabs, users,
    };

    let home_message = RootMessage::Shell(ShellNodeMessage::Outlet(ShellOutletMessage::HomePage(
        home::Message::Clicked,
    )));
    assert_eq!(home_message.owner_name(), "home::Page");

    let layout_message =
        RootMessage::Shell(ShellNodeMessage::Layout(shell::Message::ToggleSidebar));
    assert_eq!(layout_message.owner_name(), "shell::Shell");

    let posts_message = RootMessage::Shell(ShellNodeMessage::Outlet(
        ShellOutletMessage::UsersLayout(UsersLayoutNodeMessage::Outlet(
            UsersLayoutOutletMessage::UserTabsLayout(UserTabsLayoutNodeMessage::Outlet(
                UserTabsLayoutOutletMessage::UserTabsPosts(user_tabs::Message::Publish),
            )),
        )),
    ));
    assert_eq!(posts_message.owner_name(), "user_tabs::Posts");

    let users_layout_own = UsersLayoutNodeMessage::Layout(users::Message::Expand);
    assert_eq!(users_layout_own.owner_name(), "users::Layout");

    let users_index = ShellOutletMessage::UsersLayout(UsersLayoutNodeMessage::Outlet(
        UsersLayoutOutletMessage::UsersIndex(users::Message::View),
    ));
    assert_eq!(users_index.owner_name(), "users::Index");

    let users_about = ShellOutletMessage::UsersAbout(users::Message::Open);
    assert_eq!(users_about.owner_name(), "users::About");

    let auth_login = RootMessage::Shell(ShellNodeMessage::Outlet(ShellOutletMessage::AuthLayout(
        AuthLayoutNodeMessage::Outlet(AuthLayoutOutletMessage::AuthLogin(auth::Message::Submit)),
    )));
    assert_eq!(auth_login.owner_name(), "auth::Login");

    let converted: ShellNodeMessage = shell::Message::ToggleSidebar.into();
    assert_eq!(converted.owner_name(), "shell::Shell");
}

#[test]
fn generated_guard_alias_is_specialized_to_the_route_type() {
    let guard: app::Guard = sundae::Guard::Allow;
    assert_eq!(guard, sundae::Guard::Allow);
    let redirect: app::Guard = sundae::Guard::Redirect(Route::AuthLogin);
    assert_eq!(redirect, sundae::Guard::Redirect(Route::AuthLogin));
}

#[test]
fn tables_without_a_root_layout_generate_root_message_variants() {
    use no_root::{RootMessage, docs, guide, home};

    let docs_message = RootMessage::DocsPage(docs::Message::B);
    assert_eq!(docs_message.owner_name(), "docs::Page");

    let guide_message = RootMessage::GuidePage(guide::Message::C);
    assert_eq!(guide_message.owner_name(), "guide::Page");

    let home_message = RootMessage::HomePage(home::Message::A);
    assert_eq!(home_message.owner_name(), "home::Page");
}
