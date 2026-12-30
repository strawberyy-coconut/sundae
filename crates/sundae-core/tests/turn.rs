mod support;

#[cfg(debug_assertions)]
use std::panic::{AssertUnwindSafe, catch_unwind};

use sundae_core::testing::FakeEnvironment;
use sundae_core::{HttpResponse, TurnEffects, WaveLimitExceeded, run_turn};
use support::app_fixture::{
    AppMessage, CacheMsg, FixtureApp, LoadState, PageMsg, PageState, Route,
};
use support::collect_task;
#[cfg(debug_assertions)]
use support::panic_message;

fn run_page_turn(
    app: &mut FixtureApp,
    message: PageMsg,
) -> Result<TurnEffects<AppMessage>, WaveLimitExceeded> {
    let root = app.page_message(message);
    run_turn(app, root)
}

fn position(log: &[String], needle: &str) -> usize {
    log.iter()
        .position(|entry| entry.contains(needle))
        .unwrap_or_else(|| panic!("missing {needle:?} in log:\n{log:#?}"))
}

fn count(log: &[String], needle: &str) -> usize {
    log.iter().filter(|entry| entry.contains(needle)).count()
}

#[test]
fn guard_observes_shared_state_updated_by_the_ancestor_drain() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::SignInAndGoAdmin).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(app.session.signed_in.as_deref(), Some("ada"));
    assert_eq!(app.route, Route::Admin);

    let log = app.log();
    let page_update = position(&log, "update:page:SignInAndGoAdmin");
    let session_update = position(&log, "update:session:SignIn(\"ada\")");
    let resolve = position(&log, "resolve:Push(Admin)");
    let guard = position(&log, "guard:admin:allow");
    let subscriptions = position(&log, "subscriptions");

    assert!(
        page_update < session_update
            && session_update < resolve
            && resolve < guard
            && guard < subscriptions,
        "{log:#?}"
    );
    assert_eq!(count(&log, "guard:admin:redirect-login"), 0);
    assert_eq!(count(&log, "mount:page#2:Admin"), 1);
}

#[test]
fn guard_observes_sign_out_before_navigation_and_redirects() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);
    app.session.signed_in = Some("ada".to_owned());

    let effects = run_page_turn(&mut app, PageMsg::SignOutAndGoAdmin).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(app.session.signed_in, None);
    // The guard saw the signed-out state produced by the drain and replaced
    // the denied Admin destination with Login.
    assert_eq!(app.route, Route::Login);

    let log = app.log();
    let page_update = position(&log, "update:page:SignOutAndGoAdmin");
    let session_update = position(&log, "update:session:SignOut");
    let resolve = position(&log, "resolve:Push(Admin)");
    let redirect = position(&log, "guard:admin:redirect-login");
    let mount = position(&log, "mount:page#2:Login");
    let subscriptions = position(&log, "subscriptions");

    assert!(
        page_update < session_update
            && session_update < resolve
            && resolve < redirect
            && redirect < mount
            && mount < subscriptions,
        "{log:#?}"
    );
}

#[test]
fn wave_targets_are_ordered_innermost_first_with_shared_last() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::SignInBannerAndGoAdmin).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(app.layout.banner.as_deref(), Some("welcome"));
    assert_eq!(app.session.signed_in.as_deref(), Some("ada"));
    assert_eq!(app.route, Route::Admin);

    let log = app.log();
    let page_update = position(&log, "update:page:SignInBannerAndGoAdmin");
    let layout_update = position(&log, "update:layout:SetBanner(\"welcome\")");
    let session_update = position(&log, "update:session:SignIn(\"ada\")");
    let resolve = position(&log, "resolve:Push(Admin)");
    let guard = position(&log, "guard:admin:allow");

    // The page emitted Session before Layout, but the layout target is inner
    // and therefore applied first in the wave.
    assert!(
        page_update < layout_update
            && layout_update < session_update
            && session_update < resolve
            && resolve < guard,
        "{log:#?}"
    );
}

#[test]
fn shared_domain_work_survives_navigation_and_is_observed_on_return() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);
    let home_id = app.page_id();

    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Profile(7))).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());
    assert_eq!(app.route, Route::Profile(7));
    let profile_id = app.page_id();
    assert_ne!(profile_id, home_id);

    // The page asks the shared cache domain to ensure the profile is loaded.
    let effects = run_page_turn(&mut app, PageMsg::EnsureSharedProfile(7)).unwrap();
    let (shared_task, _subscriptions) = effects.into_parts();

    assert_eq!(env.http.pending_count(), 1);
    let pending = env.http.take_pending().unwrap();
    assert_eq!(pending.request().url, "/users/7");
    assert_eq!(app.cache.get(7), LoadState::Loading);

    // Navigate away while the shared request is still in flight.
    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Home)).unwrap();
    let (nav_task, _subscriptions) = effects.into_parts();
    assert!(collect_task(nav_task).is_empty());
    assert_eq!(app.route, Route::Home);
    assert_ne!(app.page_id(), profile_id);
    assert_eq!(app.cache.get(7), LoadState::Loading);

    // The shared request finishes after the page that requested it is gone.
    assert!(pending.respond(Ok(HttpResponse::ok("alice"))));
    let results = collect_task(shared_task);
    assert_eq!(results.len(), 1);
    assert!(
        matches!(
            &results[0],
            AppMessage::Cache(CacheMsg::ProfileLoaded(7, Ok(name))) if name == "alice"
        ),
        "unexpected shared result: {:?}",
        results[0]
    );

    let effects = run_turn(&mut app, results[0].clone()).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());
    assert_eq!(app.cache.get(7), LoadState::Loaded("alice".to_owned()));

    // Returning to the profile mounts a new page that observes the cache.
    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Profile(7))).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());
    assert_eq!(app.route, Route::Profile(7));
    assert_eq!(
        app.page,
        PageState::Profile {
            user_id: 7,
            load: LoadState::Loaded("alice".to_owned()),
        }
    );
}

#[test]
fn stale_page_task_result_is_rejected_after_the_page_is_replaced() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Profile(1))).unwrap();
    let _ = effects.into_parts();
    let old_page_id = app.page_id();

    let effects = run_page_turn(&mut app, PageMsg::Load).unwrap();
    let (old_task, _subscriptions) = effects.into_parts();
    assert_eq!(env.http.pending_count(), 1);
    let pending = env.http.take_pending().unwrap();
    assert_eq!(pending.request().url, "/users/1");
    assert_eq!(
        app.page,
        PageState::Profile {
            user_id: 1,
            load: LoadState::Loading,
        }
    );

    // Remount the same page type with a different identity parameter.
    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Profile(2))).unwrap();
    let _ = effects.into_parts();
    let new_page_id = app.page_id();
    assert_ne!(new_page_id, old_page_id);
    assert_eq!(
        app.page,
        PageState::Profile {
            user_id: 2,
            load: LoadState::Idle,
        }
    );

    // The old page's request completes late. Its result is addressed to the
    // old instance and must not touch the current page.
    assert!(pending.respond(Ok(HttpResponse::ok("old-user"))));
    let results = collect_task(old_task);
    assert_eq!(results.len(), 1);
    match &results[0] {
        AppMessage::Page {
            target,
            message: PageMsg::Loaded(Ok(name)),
        } => {
            assert_eq!(*target, old_page_id);
            assert_eq!(name, "old-user");
        }
        other => panic!("unexpected page result: {other:?}"),
    }

    let effects = run_turn(&mut app, results[0].clone()).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(
        app.page,
        PageState::Profile {
            user_id: 2,
            load: LoadState::Idle,
        }
    );
    let stale_entry = format!("stale:page-result:{}", old_page_id.get());
    assert!(
        app.log().iter().any(|entry| entry == &stale_entry),
        "{:#?}",
        app.log()
    );
}

#[cfg(debug_assertions)]
#[test]
fn conflicting_navigation_intents_panic_with_emitting_owners() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = run_page_turn(&mut app, PageMsg::ConflictNavigation);
    }));

    let message = panic_message(result.unwrap_err());
    assert!(
        message.contains("conflicting navigation intents"),
        "{message}"
    );
    assert!(message.contains("`page`"), "{message}");
    assert!(message.contains("`layout`"), "{message}");
}

#[cfg(not(debug_assertions))]
#[test]
fn conflicting_navigation_intents_keep_first_in_release_builds() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::ConflictNavigation).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    // The page's Push(Settings) came first; the layout's later Replace(Admin)
    // is ignored in release builds.
    assert_eq!(app.route, Route::Settings);
    let log = app.log();
    assert_eq!(count(&log, "resolve:Push(Settings)"), 1);
    assert_eq!(count(&log, "resolve:"), 1);
    assert_eq!(count(&log, "guard:"), 0);
}

#[test]
fn agreeing_navigation_intents_are_coalesced_and_resolved_once() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::AgreeNavigation).unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(app.route, Route::Settings);
    let log = app.log();
    assert_eq!(count(&log, "resolve:Push(Settings)"), 1);
    assert_eq!(
        log.iter()
            .filter(|entry| entry.starts_with("mount:page#"))
            .count(),
        2
    );
}

#[test]
fn layout_upstream_message_can_navigate_after_drain() {
    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);
    let effects = run_page_turn(
        &mut app,
        PageMsg::SetBannerAndGoSettings("hello".to_owned()),
    )
    .unwrap();
    let (task, _subscriptions) = effects.into_parts();
    assert!(collect_task(task).is_empty());

    assert_eq!(app.layout.banner.as_deref(), Some("hello"));
    assert_eq!(app.route, Route::Settings);
    let log = app.log();
    let page_update = position(&log, "update:page:SetBannerAndGoSettings(\"hello\")");
    let layout_update = position(&log, "update:layout:SetBanner(\"hello\")");
    let resolve = position(&log, "resolve:Push(Settings)");
    let mount = position(&log, "mount:page#2:Settings");
    let subscriptions = position(&log, "subscriptions");
    assert!(
        page_update < layout_update
            && layout_update < resolve
            && resolve < mount
            && mount < subscriptions,
        "{log:#?}"
    );
}

#[test]
fn turn_effects_report_history_actions_for_push_replace_redirect_and_history_moves() {
    use sundae_core::{HistoryAction, Nav, RuntimeApp};

    let env = FakeEnvironment::new();
    let mut app = FixtureApp::new(&env);

    let effects = run_page_turn(&mut app, PageMsg::Go(Route::Profile(7))).unwrap();
    assert_eq!(
        effects.history_action(),
        Some(&HistoryAction::Push("/users/7".to_owned()))
    );

    app.session.signed_in = Some("ada".to_owned());
    let mut effects = run_page_turn(&mut app, PageMsg::SignOutAndGoAdmin).unwrap();
    assert_eq!(
        effects.history_action(),
        Some(&HistoryAction::Replace("/login".to_owned()))
    );
    assert_eq!(
        effects.take_history_action(),
        Some(HistoryAction::Replace("/login".to_owned()))
    );
    assert!(effects.history_action().is_none());

    let mut effects = run_page_turn(&mut app, PageMsg::SignInAndGoAdmin).unwrap();
    assert_eq!(
        effects.take_history_action(),
        Some(HistoryAction::Push("/admin".to_owned()))
    );

    assert_eq!(app.resolve_navigation(Nav::Back), Some(HistoryAction::Back));
    assert_eq!(
        app.resolve_navigation(Nav::Forward),
        Some(HistoryAction::Forward)
    );
}
