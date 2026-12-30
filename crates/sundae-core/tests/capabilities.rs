mod support;

use futures::executor::block_on;
use sundae_core::testing::FakeEnvironment;
use sundae_core::{HttpClient, HttpRequest, HttpResponse, Task};
use support::collect_task;

#[test]
fn fake_environment_capabilities_share_state_with_test_handles() {
    let env = FakeEnvironment::new();
    let capabilities = env.capabilities();

    assert_eq!(capabilities.clock().now_millis(), 0);
    env.clock.advance(25);
    assert_eq!(capabilities.clock().now_millis(), 25);
    env.clock.set(100);
    assert_eq!(capabilities.clock().now_millis(), 100);

    env.storage.write("token", b"abc");
    assert_eq!(
        block_on(capabilities.storage().get("token".to_owned())).unwrap(),
        Some(b"abc".to_vec())
    );
    block_on(
        capabilities
            .storage()
            .set("theme".to_owned(), b"dark".to_vec()),
    )
    .unwrap();
    assert_eq!(env.storage.read("theme"), Some(b"dark".to_vec()));
    assert_eq!(
        block_on(capabilities.storage().get("missing".to_owned())).unwrap(),
        None
    );

    assert_eq!(block_on(capabilities.clipboard().read_text()).unwrap(), "");
    block_on(capabilities.clipboard().write_text("copied".to_owned())).unwrap();
    assert_eq!(env.clipboard.text().as_deref(), Some("copied"));
    assert_eq!(
        block_on(capabilities.clipboard().read_text()).unwrap(),
        "copied"
    );
    env.clipboard.set_text("external");
    assert_eq!(
        block_on(capabilities.clipboard().read_text()).unwrap(),
        "external"
    );
}

#[test]
fn fake_http_holds_requests_until_the_test_responds() {
    let env = FakeEnvironment::new();
    let capabilities = env.capabilities();

    let request = HttpRequest::get("/users/7");
    let response = capabilities.http().execute(request.clone());
    assert_eq!(env.http.pending_count(), 1);

    let pending = env.http.take_pending().unwrap();
    assert_eq!(pending.request(), &request);
    assert_eq!(env.http.pending_count(), 0);
    assert!(pending.respond(Ok(HttpResponse::ok("ada"))));

    assert_eq!(block_on(response), Ok(HttpResponse::ok("ada")));
}

#[test]
fn fake_http_reports_cancelled_requests_as_errors() {
    let env = FakeEnvironment::new();
    let future = env.http.execute(HttpRequest::get("/broken"));
    let pending = env.http.take_pending().unwrap();
    drop(pending);

    let error = block_on(future).unwrap_err();
    assert!(error.message.contains("cancelled"), "{error}");
}

#[test]
fn task_futures_can_use_fake_capabilities_deterministically() {
    let env = FakeEnvironment::new();
    let capabilities = env.capabilities();
    let http = capabilities.http();
    let clock = capabilities.clock();

    let response = http.execute(HttpRequest::get("/ping"));
    let task = Task::future(async move {
        let response = response.await;
        (response.map(|response| response.body), clock.now_millis())
    });

    env.clock.set(500);
    let pending = env.http.take_pending().unwrap();
    assert!(pending.respond(Ok(HttpResponse::ok("pong"))));

    let results = collect_task(task);
    assert_eq!(results, [(Ok(b"pong".to_vec()), 500)]);
}
