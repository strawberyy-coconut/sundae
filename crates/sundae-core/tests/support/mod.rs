#![allow(dead_code)]

pub mod app_fixture;
pub mod layout_app;

use futures::StreamExt;
use iced_runtime::Action;
use sundae_core::{NodeId, RouteChain, RouteTree, Task};

/// Drive a task to completion and collect the messages it produces.
///
/// The fixture tests only construct ordinary futures/streams, so the futures
/// executor is enough; no iced runtime or window is needed.
pub fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else {
        "non-string panic payload".to_owned()
    }
}

pub fn collect_task<M: 'static>(task: Task<M>) -> Vec<M> {
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    futures::executor::block_on(
        stream
            .filter_map(|action| async move {
                match action {
                    Action::Output(message) => Some(message),
                    _ => None,
                }
            })
            .collect(),
    )
}

/// Node handles for the demo tree used across core tests.
///
/// ```text
/// root
/// └─ shell (layout)
///    ├─ "/"                    home
///    ├─ scope "/users"
///    │  ├─ layout users
///    │  │  ├─ "/"              users_index
///    │  │  └─ scope "/{id}"
///    │  │     ├─ layout user_tabs
///    │  │     │  ├─ "/"        overview
///    │  │     │  ├─ "/posts"   posts
///    │  │     │  └─ "/settings" settings
///    │  │     └─ "/billing"    billing   (not wrapped by user_tabs)
///    │  └─ "/about"            about     (not wrapped by users)
///    ├─ layout auth
///    │  ├─ "/login"            login
///    │  └─ "/register"         register
///    └─ "/files/{*rest}"       files
/// ```
pub struct Demo {
    pub tree: RouteTree,
    pub shell: NodeId,
    pub home: NodeId,
    pub users_scope: NodeId,
    pub users_layout: NodeId,
    pub users_index: NodeId,
    pub id_scope: NodeId,
    pub user_tabs: NodeId,
    pub overview: NodeId,
    pub posts: NodeId,
    pub settings: NodeId,
    pub billing: NodeId,
    pub about: NodeId,
    pub auth: NodeId,
    pub login: NodeId,
    pub register: NodeId,
    pub files: NodeId,
}

pub fn demo() -> Demo {
    let mut tree = RouteTree::new();
    let root = tree.root();

    let shell = tree.add_layout(root).unwrap();
    let home = tree.add_page(shell, "/").unwrap();

    let users_scope = tree.add_scope(shell, "/users").unwrap();
    let users_layout = tree.add_layout(users_scope).unwrap();
    let users_index = tree.add_page(users_layout, "/").unwrap();

    let id_scope = tree.add_scope(users_layout, "/{id}").unwrap();
    let user_tabs = tree.add_layout(id_scope).unwrap();
    let overview = tree.add_page(user_tabs, "/").unwrap();
    let posts = tree.add_page(user_tabs, "/posts").unwrap();
    let settings = tree.add_page(user_tabs, "/settings").unwrap();
    let billing = tree.add_page(id_scope, "/billing").unwrap();

    let about = tree.add_page(users_scope, "/about").unwrap();

    let auth = tree.add_layout(shell).unwrap();
    let login = tree.add_page(auth, "/login").unwrap();
    let register = tree.add_page(auth, "/register").unwrap();

    let files = tree.add_page(shell, "/files/{*rest}").unwrap();

    Demo {
        tree,
        shell,
        home,
        users_scope,
        users_layout,
        users_index,
        id_scope,
        user_tabs,
        overview,
        posts,
        settings,
        billing,
        about,
        auth,
        login,
        register,
        files,
    }
}

pub fn chain(demo: &Demo, page: NodeId, captures: &[(&str, &str)]) -> RouteChain {
    demo.tree.chain_keys(page, captures).unwrap()
}
