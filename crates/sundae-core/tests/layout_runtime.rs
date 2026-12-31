mod support;

use support::layout_app::{
    LayoutApp, PageMsg, PageState, Route, SessionState, SettingsState, Shared,
};

fn signed_in(user_id: u64, admin: bool) -> Shared {
    Shared {
        session: SessionState {
            signed_in: true,
            user_id: Some(user_id),
            admin,
        },
        settings: SettingsState::default(),
    }
}

fn count_prefix(log: &[String], prefix: &str) -> usize {
    log.iter().filter(|entry| entry.starts_with(prefix)).count()
}

fn position(log: &[String], needle: &str) -> usize {
    log.iter()
        .position(|entry| entry.contains(needle))
        .unwrap_or_else(|| panic!("missing {needle:?} in log:\n{log:#?}"))
}

fn count(log: &[String], needle: &str) -> usize {
    log.iter().filter(|entry| entry.contains(needle)).count()
}

fn profile_state(app: &LayoutApp) -> &support::layout_app::ProfilePage {
    match &app.page.as_ref().expect("page mounted").state {
        PageState::Profile(state) => state,
        other => panic!("expected profile page, got {other:?}"),
    }
}

fn settings_state(app: &LayoutApp) -> &support::layout_app::SettingsPage {
    match &app.page.as_ref().expect("page mounted").state {
        PageState::Settings(state) => state,
        other => panic!("expected settings page, got {other:?}"),
    }
}

#[test]
fn child_navigation_preserves_layout_state_and_handles_scope_messages() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/users/42?tab=posts&page=1");

    assert_eq!(app.route, Some(Route::Profile(42)));
    let shell_id = app.shell_id().unwrap();
    let tabs_id = app.tabs_id().unwrap();
    let profile_id = app.page_id().unwrap();

    let shell = app.shell.as_ref().unwrap();
    assert_eq!(shell.banner, "shell");
    let tabs = app.tabs.as_ref().unwrap();
    assert_eq!(tabs.tab, "overview");
    assert_eq!(tabs.user_id, 42);
    assert_eq!(tabs.shell_banner_at_mount, "shell");
    assert_eq!(
        profile_state(&app).label,
        "user=42 tab=posts page=1 admin=true tabs_tab=overview"
    );

    app.send_page(PageMsg::Increment);
    assert_eq!(profile_state(&app).clicks, 1);
    assert_eq!(
        profile_state(&app).label,
        "user=42 query=posts tabs=overview shell=shell admin=true"
    );

    // The page sends to its parent tabs layout via Scope::send; the tabs
    // layout reads its ancestor shell view and sends a message to it. Both
    // ancestor updates happen after the page update in the same synchronous drain.
    app.send_page(PageMsg::SelectTab("activity".to_owned()));

    let tabs = app.tabs.as_ref().unwrap();
    assert_eq!(tabs.tab, "activity");
    let shell = app.shell.as_ref().unwrap();
    assert_eq!(shell.banner, "tab:42:activity:shell");
    assert_eq!(app.tabs_id().unwrap(), tabs_id);
    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert_eq!(app.page_id().unwrap(), profile_id);

    let log = app.log();
    let page_update = position(&log, "update:page:SelectTab(\"activity\")");
    let tabs_update = position(&log, "update:tabs:Select(\"activity\")");
    let shell_update = position(&log, "update:shell:SetBanner(\"tab:42:activity:shell\")");
    assert!(
        page_update < tabs_update && tabs_update < shell_update,
        "{log:#?}"
    );

    // The page observes the updated ancestor state on its next update.
    app.send_page(PageMsg::Increment);
    assert_eq!(profile_state(&app).clicks, 2);
    assert_eq!(
        profile_state(&app).label,
        "user=42 query=posts tabs=activity shell=tab:42:activity:shell admin=true"
    );

    // Moving to a sibling page keeps both layouts, their state, and their ids.
    app.visit("/users/42/settings");
    assert_eq!(app.route, Some(Route::Settings(42)));
    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert_eq!(app.tabs_id().unwrap(), tabs_id);
    assert_ne!(app.page_id().unwrap(), profile_id);
    assert_eq!(app.tabs.as_ref().unwrap().tab, "activity");
    let settings = settings_state(&app);
    assert_eq!(settings.greeting_at_mount, "hello:admin=true");
    assert_eq!(settings.observed_greeting, "hello:activity");

    let log = app.log();
    assert_eq!(count_prefix(&log, "unmount:tabs"), 0);
    assert_eq!(count_prefix(&log, "unmount:shell"), 0);
    assert_eq!(count_prefix(&log, "mount:tabs"), 1);
    assert_eq!(count_prefix(&log, "mount:shell"), 1);
}

#[test]
fn shared_settings_domain_is_observed_through_projection_extractors() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/users/42/settings");
    let page_id = app.page_id().unwrap();

    app.send_page(PageMsg::SetGreeting("hi".to_owned()));
    assert_eq!(app.shared.settings.greeting, "hi");
    assert_eq!(settings_state(&app).observed_greeting, "hello:overview");
    assert_eq!(app.page_id().unwrap(), page_id);

    app.send_page(PageMsg::Increment);
    assert_eq!(settings_state(&app).clicks, 1);
    assert_eq!(settings_state(&app).observed_greeting, "hi:overview");
    assert_eq!(settings_state(&app).greeting_at_mount, "hello:admin=true");

    let log = app.log();
    let domain_update = position(&log, "update:settings:SetGreeting(\"hi\")");
    let page_update = position(&log, "update:page:Increment");
    assert!(domain_update < page_update, "{log:#?}");
}

#[test]
fn changing_an_identity_capture_remounts_tabs_and_page_but_keeps_shell() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/users/42");
    app.send_page(PageMsg::SelectTab("activity".to_owned()));

    let shell_id = app.shell_id().unwrap();
    let tabs_id = app.tabs_id().unwrap();
    let page_id = app.page_id().unwrap();
    assert_eq!(app.tabs.as_ref().unwrap().tab, "activity");

    // Admin may visit another user's route; the id capture changes identity
    // for the tabs layout and page but not for the outer shell.
    app.visit("/users/7");
    assert_eq!(app.route, Some(Route::Profile(7)));
    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert_ne!(app.tabs_id().unwrap(), tabs_id);
    assert_ne!(app.page_id().unwrap(), page_id);
    let tabs = app.tabs.as_ref().unwrap();
    assert_eq!(tabs.user_id, 7);
    assert_eq!(tabs.tab, "overview");
    assert_eq!(tabs.shell_banner_at_mount, "tab:42:activity:shell");

    let log = app.log();
    assert_eq!(count_prefix(&log, "mount:tabs"), 2);
    assert_eq!(count_prefix(&log, "unmount:tabs"), 1);
    assert_eq!(count_prefix(&log, "mount:shell"), 1);
    assert_eq!(count_prefix(&log, "unmount:shell"), 0);
}

#[test]
fn leaving_a_layout_block_drops_its_state_and_keeps_the_shell() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/users/42");
    app.send_page(PageMsg::SelectTab("activity".to_owned()));
    let shell_id = app.shell_id().unwrap();
    let tabs_id = app.tabs_id().unwrap();
    let page_id = app.page_id().unwrap();

    app.visit("/");
    assert_eq!(app.route, Some(Route::Home));
    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert!(app.tabs.is_none());
    assert!(app.tabs_id().is_none());
    assert_ne!(app.page_id().unwrap(), page_id);
    assert!(matches!(
        app.page.as_ref().unwrap().state,
        PageState::Home(_)
    ));

    let log = app.log();
    assert_eq!(count_prefix(&log, "mount:tabs"), 1);
    assert_eq!(count_prefix(&log, "unmount:tabs"), 1);
    assert_eq!(count_prefix(&log, "mount:shell"), 1);
    assert_eq!(count_prefix(&log, "unmount:shell"), 0);
    assert!(
        log.iter()
            .any(|entry| entry == &format!("unmount:page#{}", page_id.get()))
    );

    // Returning mounts a fresh tabs layout with default state.
    app.visit("/users/42");
    assert_ne!(app.tabs_id().unwrap(), tabs_id);
    assert_eq!(app.tabs.as_ref().unwrap().tab, "overview");
    assert_eq!(count_prefix(&app.log(), "mount:tabs"), 2);
}

#[test]
fn query_only_navigation_keeps_instances_but_reevaluates_guards_and_extractors() {
    let mut app = LayoutApp::new(signed_in(42, false));
    app.visit("/users/42?tab=posts&page=1");
    let shell_id = app.shell_id().unwrap();
    let tabs_id = app.tabs_id().unwrap();
    let page_id = app.page_id().unwrap();
    app.send_page(PageMsg::Increment);
    assert_eq!(profile_state(&app).clicks, 1);

    let log_mark = app.log().len();
    app.visit("/users/42?tab=activity&page=2");

    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert_eq!(app.tabs_id().unwrap(), tabs_id);
    assert_eq!(app.page_id().unwrap(), page_id);
    assert_eq!(profile_state(&app).clicks, 1);
    let log = app.log();
    let after = &log[log_mark..];
    assert_eq!(count(after, "unmount:"), 0);
    assert_eq!(count_prefix(after, "mount:"), 0);
    assert_eq!(count(after, "guard:users:allow"), 1);
    assert_eq!(count(after, "guard:tabs:allow"), 1);
    assert_eq!(count(after, "guard:self:allow"), 1);

    // Extractors see the new query while page state survives.
    app.send_page(PageMsg::Increment);
    assert_eq!(profile_state(&app).clicks, 2);
    assert_eq!(
        profile_state(&app).label,
        "user=42 query=activity tabs=overview shell=shell admin=false"
    );
}

#[test]
fn preserved_layout_guards_are_reevaluated_after_the_drain_updates_state() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/users/42");
    let shell_id = app.shell_id().unwrap();
    let page_id = app.page_id().unwrap();

    app.send_page(PageMsg::SignOutAndGoSettings);

    assert!(!app.shared.session.signed_in);
    assert_eq!(app.route, Some(Route::Login));
    assert_eq!(app.shell_id().unwrap(), shell_id);
    assert!(app.tabs.is_none());
    assert_ne!(app.page_id().unwrap(), page_id);
    match &app.page.as_ref().unwrap().state {
        PageState::Login(login) => assert!(!login.signed_in_at_mount),
        other => panic!("expected login page, got {other:?}"),
    }

    let log = app.log();
    let page_update = position(&log, "update:page:SignOutAndGoSettings");
    let session_update = position(&log, "update:session:SignOut");
    let resolve = position(&log, "resolve:/users/42/settings");
    let users_guard = position(&log, "guard:users:redirect");
    let tabs_guard = position(&log, "guard:tabs:redirect");
    let self_guard = position(&log, "guard:self:redirect");
    let unmount_tabs = position(&log, "unmount:tabs");
    let mount_login = position(&log, "mount:page:/login");

    assert!(page_update < session_update, "{log:#?}");
    assert!(session_update < resolve, "{log:#?}");
    assert!(resolve < users_guard, "{log:#?}");
    assert!(
        users_guard < tabs_guard && tabs_guard < self_guard,
        "{log:#?}"
    );
    assert!(self_guard < unmount_tabs, "{log:#?}");
    assert!(unmount_tabs < mount_login, "{log:#?}");
}

#[test]
fn guards_redirect_unsigned_and_denied_navigation() {
    // Signed out visiting a protected route redirects to Login.
    let mut app = LayoutApp::new(Shared::default());
    app.visit("/users/42");
    assert_eq!(app.route, Some(Route::Login));
    assert!(app.tabs.is_none());
    match &app.page.as_ref().unwrap().state {
        PageState::Login(login) => assert!(!login.signed_in_at_mount),
        other => panic!("expected login page, got {other:?}"),
    }
    let log = app.log();
    assert_eq!(count(&log, "guard:users:redirect"), 1);
    assert_eq!(count(&log, "guard:tabs:allow"), 0);

    // A signed-in non-admin visiting another user's profile is denied with
    // NotFound, which resolves to the app's not-found state.
    let mut app = LayoutApp::new(signed_in(42, false));
    app.visit("/users/42");
    assert_eq!(app.route, Some(Route::Profile(42)));
    app.visit("/users/7");
    assert_eq!(app.route, None);
    assert!(app.page.is_none());
    assert!(app.tabs.is_none());
    let log = app.log();
    assert!(log.iter().any(|entry| entry == "guard:self:not-found"));
    assert_eq!(log.last().map(String::as_str), Some("state:not-found"));
}

#[test]
fn redirect_loops_are_bounded_and_fall_back_to_not_found_with_a_chain_report() {
    let mut app = LayoutApp::new(signed_in(42, true));
    app.visit("/loop");

    assert_eq!(app.route, None);
    assert!(app.page.is_none());
    let log = app.log();
    let loop_line = log
        .iter()
        .find(|entry| entry.starts_with("redirect-loop:"))
        .unwrap_or_else(|| panic!("missing redirect loop report: {log:#?}"));
    // The initial destination plus nine attempted redirects are in the chain.
    assert_eq!(loop_line.matches("/loop").count(), 10, "{loop_line}");
    assert_eq!(count(&log, "guard:loop:redirect"), 9);
    assert!(log.iter().any(|entry| entry == "state:loop-fallback"));
}
