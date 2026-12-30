mod support;

use sundae_core::{Capture, NodeId, NodeKind, RouteTree, TreeError};
use sundae_routing::{PathError, Pattern, Probe, Router};
use support::{chain, demo};

#[test]
fn full_paths_are_composed_from_scopes_and_page_entries() {
    let demo = demo();

    assert_eq!(demo.tree.page_pattern(demo.home).unwrap().as_str(), "/");
    assert_eq!(
        demo.tree.page_pattern(demo.users_index).unwrap().as_str(),
        "/users"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.overview).unwrap().as_str(),
        "/users/{id}"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.posts).unwrap().as_str(),
        "/users/{id}/posts"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.settings).unwrap().as_str(),
        "/users/{id}/settings"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.billing).unwrap().as_str(),
        "/users/{id}/billing"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.about).unwrap().as_str(),
        "/users/about"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.login).unwrap().as_str(),
        "/login"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.register).unwrap().as_str(),
        "/register"
    );
    assert_eq!(
        demo.tree.page_pattern(demo.files).unwrap().as_str(),
        "/files/{*rest}"
    );
}

#[test]
fn all_page_paths_probe_as_a_valid_matchit_table() {
    let demo = demo();
    let mut probe = Probe::new();
    let mut count = 0;

    for page in demo.tree.pages() {
        let pattern = demo.tree.page_pattern(page).unwrap();
        probe
            .insert(&pattern)
            .unwrap_or_else(|error| panic!("{pattern} failed probe: {error}"));
        count += 1;
    }

    assert_eq!(count, 10);
}

#[test]
fn runtime_router_dispatches_the_composed_table() {
    let demo = demo();
    let mut router = Router::new();
    for page in demo.tree.pages() {
        let pattern = demo.tree.page_pattern(page).unwrap();
        router.insert(&pattern, page).unwrap();
    }

    assert_eq!(*router.at("/").unwrap().id(), demo.home);
    assert_eq!(*router.at("/users").unwrap().id(), demo.users_index);
    assert_eq!(*router.at("/users/42").unwrap().id(), demo.overview);
    assert_eq!(*router.at("/users/42/posts").unwrap().id(), demo.posts);
    assert_eq!(
        *router.at("/users/42/settings?tab=x").unwrap().id(),
        demo.settings
    );
    assert_eq!(*router.at("/users/42/billing").unwrap().id(), demo.billing);
    // Static segments win over captures.
    assert_eq!(*router.at("/users/about").unwrap().id(), demo.about);
    assert_eq!(*router.at("/login").unwrap().id(), demo.login);
    assert_eq!(*router.at("/register#form").unwrap().id(), demo.register);

    let files = router.at("/files/docs/getting-started.md").unwrap();
    assert_eq!(*files.id(), demo.files);
    assert_eq!(files.param("rest"), Some("docs/getting-started.md"));

    let posts = router.at("/users/7/posts").unwrap();
    assert_eq!(posts.param("id"), Some("7"));
}

#[test]
fn pages_are_leaves() {
    let mut tree = RouteTree::new();
    let root = tree.root();
    let page = tree.add_page(root, "/leaf").unwrap();

    assert_eq!(
        tree.add_scope(page, "/child"),
        Err(TreeError::PageHasChildren(page))
    );
    assert_eq!(tree.add_layout(page), Err(TreeError::PageHasChildren(page)));
    assert_eq!(
        tree.add_page(page, "/child"),
        Err(TreeError::PageHasChildren(page))
    );
}

#[test]
fn builder_rejects_invalid_patterns_and_duplicate_captures() {
    let mut tree = RouteTree::new();
    let root = tree.root();

    assert_eq!(
        tree.add_scope(root, "/files/{*rest}"),
        Err(TreeError::Path(PathError::WildcardNotAllowed))
    );
    assert_eq!(
        tree.add_page(root, "/img-{id}.png"),
        Err(TreeError::Path(PathError::UnsupportedSegment(
            "img-{id}.png".into()
        )))
    );

    let user = tree.add_scope(root, "/users/{id}").unwrap();
    assert_eq!(
        tree.add_page(user, "/posts/{id}"),
        Err(TreeError::DuplicateCapture("id".into()))
    );
    assert_eq!(
        tree.add_scope(user, "/{id}"),
        Err(TreeError::DuplicateCapture("id".into()))
    );
    assert_eq!(
        tree.add_layout(NodeId::new(99)),
        Err(TreeError::UnknownNode(NodeId::new(99)))
    );
}

#[test]
fn only_pages_have_composed_paths_and_chains() {
    let demo = demo();
    assert_eq!(
        demo.tree.page_pattern(demo.users_layout),
        Err(TreeError::NotAPage(demo.users_layout))
    );
    assert_eq!(
        demo.tree.chain_keys(demo.shell, &[]),
        Err(TreeError::NotAPage(demo.shell))
    );
}

#[test]
fn identity_keys_include_captures_at_or_above_each_node() {
    let demo = demo();
    let chain = chain(&demo, demo.posts, &[("id", "42")]);

    let layouts = chain.layouts();
    assert_eq!(layouts.len(), 3);
    assert_eq!(layouts[0].node(), demo.shell);
    assert_eq!(layouts[0].captures(), &[]);
    assert_eq!(layouts[1].node(), demo.users_layout);
    assert_eq!(layouts[1].captures(), &[]);
    assert_eq!(layouts[2].node(), demo.user_tabs);
    assert_eq!(layouts[2].captures(), &[Capture::new("id", "42")]);
    assert_eq!(layouts[2].capture("id"), Some("42"));

    assert_eq!(chain.page().node(), demo.posts);
    assert_eq!(chain.page().captures(), &[Capture::new("id", "42")]);
}

#[test]
fn captures_flow_only_to_layouts_below_the_scope_that_introduces_them() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "42")]);
    let billing = chain(&demo, demo.billing, &[("id", "42")]);
    let about = chain(&demo, demo.about, &[]);

    // The user_tabs layout carries the id, the layouts above the capture do not.
    assert_eq!(posts.layouts()[2].node(), demo.user_tabs);
    assert_eq!(posts.layouts()[2].capture("id"), Some("42"));
    assert_eq!(posts.layouts()[1].capture("id"), None);

    // Billing shares the scope but is outside the user_tabs layout block.
    assert_eq!(billing.layouts().len(), 2);
    assert_eq!(billing.layouts()[1].node(), demo.users_layout);
    assert_eq!(billing.page().captures(), &[Capture::new("id", "42")]);

    // About is under /users but outside the users layout block and has no id.
    assert_eq!(about.layouts().len(), 1);
    assert_eq!(about.layouts()[0].node(), demo.shell);
    assert_eq!(about.page().captures(), &[]);
}

#[test]
fn page_wildcards_are_part_of_page_identity_only() {
    let demo = demo();
    let a = chain(&demo, demo.files, &[("rest", "docs/a.md")]);
    let b = chain(&demo, demo.files, &[("rest", "docs/b.md")]);

    assert_eq!(a.layouts().len(), 1);
    assert_eq!(a.layouts()[0].node(), demo.shell);
    assert_eq!(a.layouts()[0].captures(), &[]);
    assert_eq!(a.page().captures(), &[Capture::new("rest", "docs/a.md")]);
    assert_ne!(a.page(), b.page());
    assert_eq!(a.layouts()[0], b.layouts()[0]);
}

#[test]
fn changing_a_capture_changes_only_nodes_below_the_scope() {
    let demo = demo();
    let first = chain(&demo, demo.posts, &[("id", "1")]);
    let second = chain(&demo, demo.posts, &[("id", "2")]);

    assert_eq!(&first.layouts()[..2], &second.layouts()[..2]);
    assert_ne!(first.layouts()[2], second.layouts()[2]);
    assert_ne!(first.page(), second.page());
}

#[test]
fn missing_and_unexpected_captures_are_errors() {
    let demo = demo();

    assert_eq!(
        demo.tree.chain_keys(demo.posts, &[]),
        Err(TreeError::MissingCapture("id".into()))
    );
    assert_eq!(
        demo.tree
            .chain_keys(demo.posts, &[("id", "1"), ("extra", "x")]),
        Err(TreeError::UnexpectedCapture("extra".into()))
    );
    assert_eq!(
        demo.tree.chain_keys(demo.about, &[("id", "1")]),
        Err(TreeError::UnexpectedCapture("id".into()))
    );
    assert_eq!(
        demo.tree.chain_keys(demo.files, &[]),
        Err(TreeError::MissingCapture("rest".into()))
    );
}

#[test]
fn root_and_layout_kinds_are_visible() {
    let demo = demo();
    assert_eq!(
        demo.tree.node(demo.tree.root()).unwrap().kind(),
        &NodeKind::Root
    );
    assert_eq!(
        demo.tree.node(demo.shell).unwrap().kind(),
        &NodeKind::Layout
    );
    assert_eq!(
        demo.tree.node(demo.users_scope).unwrap().kind(),
        &NodeKind::Scope(Pattern::parse_prefix("/users").unwrap())
    );
    assert_eq!(
        demo.tree.node(demo.posts).unwrap().kind(),
        &NodeKind::Page(Pattern::parse("/posts").unwrap())
    );
    assert_eq!(
        demo.tree.node(demo.posts).unwrap().parent(),
        Some(demo.user_tabs)
    );
}
