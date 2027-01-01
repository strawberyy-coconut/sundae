//! Host-side flow checks for Guestbook using the public `sundae` API only.

use guestbook_app::routes;
use sundae::{History, HistoryAction, HostedApp, MemoryHistory};

#[test]
fn initial_guard_redirect_records_replace_with_return_target() {
    let mut history = MemoryHistory::new("/compose?from=deep#top");
    let mut app = routes::App::create();
    app.visit(&history.current_path());

    // The guard redirects to login carrying the attempted location (including
    // query and fragment) in the `next` parameter.
    let resolved = app.location().expect("guard redirect mounted login");
    assert_eq!(resolved, "/login?next=%2Fcompose%3Ffrom%3Ddeep%23top");

    // `visit` records a Replace for the redirected target. The host history is
    // untouched until it is flushed.
    assert_eq!(
        app.pending_history_action(),
        Some(&HistoryAction::Replace(resolved.clone()))
    );
    assert_eq!(history.current_path(), "/compose?from=deep#top");

    // `visit_and_flush` is the host boot helper: visit + flush.
    let mut booted = routes::App::create();
    booted.visit_and_flush(&mut history);
    assert_eq!(history.current_path(), resolved);
    assert_eq!(history.entries(), std::slice::from_ref(&resolved));
    assert!(booted.pending_history_action().is_none());
}

#[test]
fn return_target_parses_into_a_typed_nav_target() {
    let target =
        routes::Route::parse_target("/compose?from=deep#top").expect("valid return target");
    assert_eq!(target.route(), &routes::Route::ComposePage);
    assert_eq!(target.query_string(), Some("from=deep"));
    assert_eq!(target.fragment(), Some("top"));

    assert!(routes::Route::parse_target("/not-a-route").is_err());
    assert!(routes::Route::parse_target("/messages/not-a-number").is_err());
}

#[test]
fn ordinary_navigation_preserves_query_and_fragment() {
    let mut history = MemoryHistory::new("/messages/2?filter=pinned&sort=new#list");
    let mut app = routes::App::create();
    app.visit(&history.current_path());
    app.flush_history(&mut history);

    assert_eq!(
        app.location().as_deref(),
        Some("/messages/2?filter=pinned&sort=new#list")
    );

    // Signing in through the root state scope is an ordinary message update;
    // no navigation is requested, so the location and history stay put.
    app.update_with_history(
        &mut history,
        guestbook_app::routes::state::Message::SignIn {
            name: "Ada".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(
        app.location().as_deref(),
        Some("/messages/2?filter=pinned&sort=new#list")
    );
    assert_eq!(
        history.current_path(),
        "/messages/2?filter=pinned&sort=new#list"
    );
}

#[test]
fn return_target_is_allowed_once_signed_in() {
    let mut history = MemoryHistory::new("/login?next=%2Fcompose%3Ffrom%3Ddeep%23top");
    let mut app = routes::App::create();
    app.visit_and_flush(&mut history);
    assert_eq!(
        app.location().as_deref(),
        Some("/login?next=%2Fcompose%3Ffrom%3Ddeep%23top")
    );

    app.update_with_history(
        &mut history,
        guestbook_app::routes::state::Message::SignIn {
            name: "Ada".to_owned(),
        },
    )
    .unwrap();

    // Link activation of the decoded target runs guards after sign-in and
    // pushes the full location including query and fragment.
    app.navigate(&mut history, "/compose?from=deep#top")
        .unwrap();
    assert_eq!(app.location().as_deref(), Some("/compose?from=deep#top"));
    assert_eq!(history.current_path(), "/compose?from=deep#top");
    assert_eq!(
        history.entries(),
        [
            "/login?next=%2Fcompose%3Ffrom%3Ddeep%23top",
            "/compose?from=deep#top"
        ]
    );
}

#[test]
fn host_link_navigation_accepts_explicit_query_and_fragment() {
    let mut history = MemoryHistory::new("/messages/2?filter=pinned&sort=new#list");
    let mut app = routes::App::create();
    app.visit_and_flush(&mut history);
    app.navigate(&mut history, "/about?filter=pinned&sort=new#list")
        .unwrap();
    assert_eq!(
        app.location().as_deref(),
        Some("/about?filter=pinned&sort=new#list")
    );
}

#[test]
fn local_entry_posted_to_root_state_is_visible_on_detail_route() {
    let mut history = MemoryHistory::new("/");
    let mut app = routes::App::create();
    app.visit("/");
    app.flush_history(&mut history);
    app.update_with_history(
        &mut history,
        guestbook_app::routes::state::Message::AddEntry {
            author: "Ada".to_owned(),
            text: "A local entry".to_owned(),
        },
    )
    .unwrap();

    // The fetched seed never ran in this host test (no browser fetch), so the
    // locally added entry receives id 1.
    app.visit("/messages/1");
    assert_eq!(app.location().as_deref(), Some("/messages/1"));
}
