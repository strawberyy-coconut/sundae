use sundae_routing::{InsertError, MatchError, PathError, Pattern, Probe, Router};

fn pattern(input: &str) -> Pattern {
    Pattern::parse(input).unwrap()
}

fn router() -> Router<u32> {
    let mut router = Router::new();
    router.insert(&pattern("/"), 0).unwrap();
    router.insert(&pattern("/users"), 1).unwrap();
    router.insert(&pattern("/users/{id}"), 2).unwrap();
    router.insert(&pattern("/users/{id}/posts"), 3).unwrap();
    router.insert(&pattern("/files/{*rest}"), 4).unwrap();
    router.insert(&pattern("/about"), 5).unwrap();
    router
}

#[test]
fn matches_and_extracts_parameters() {
    let router = router();

    let root = router.at("/").unwrap();
    assert_eq!(*root.id(), 0);
    assert!(root.params().is_empty());

    let user = router.at("/users/42").unwrap();
    assert_eq!(*user.id(), 2);
    assert_eq!(user.param("id"), Some("42"));
    assert_eq!(user.param("missing"), None);

    let posts = router.at("/users/42/posts").unwrap();
    assert_eq!(*posts.id(), 3);
    assert_eq!(posts.param("id"), Some("42"));

    let files = router.at("/files/docs/getting-started.md").unwrap();
    assert_eq!(*files.id(), 4);
    assert_eq!(files.param("rest"), Some("docs/getting-started.md"));
}

#[test]
fn query_and_fragment_do_not_affect_matching() {
    let router = router();
    let matched = router.at("/users/42?tab=posts#top").unwrap();
    assert_eq!(*matched.id(), 2);
    assert_eq!(matched.param("id"), Some("42"));

    let files = router.at("/files/a/b?raw=1#frag").unwrap();
    assert_eq!(*files.id(), 4);
    assert_eq!(files.param("rest"), Some("a/b"));
}

#[test]
fn trailing_slash_is_normalized() {
    let router = router();
    assert_eq!(*router.at("/users/42/").unwrap().id(), 2);
    assert_eq!(*router.at("/users/").unwrap().id(), 1);
    assert_eq!(
        router.at("//").unwrap_err(),
        MatchError::InvalidPath(PathError::DuplicateSeparator)
    );
}

#[test]
fn malformed_and_unknown_paths_fail() {
    let router = router();
    assert_eq!(router.at("/missing").unwrap_err(), MatchError::NotFound);
    assert_eq!(
        router.at("users/42").unwrap_err(),
        MatchError::InvalidPath(PathError::MissingLeadingSlash)
    );
    assert_eq!(
        router.at("/users//42").unwrap_err(),
        MatchError::InvalidPath(PathError::DuplicateSeparator)
    );
    assert_eq!(
        router.at("").unwrap_err(),
        MatchError::InvalidPath(PathError::Empty)
    );
}

#[test]
fn static_segments_shadow_captures() {
    let mut router = Router::new();
    router.insert(&pattern("/users/{id}"), "capture").unwrap();
    router.insert(&pattern("/users/new"), "static").unwrap();

    assert_eq!(*router.at("/users/new").unwrap().id(), "static");
    assert_eq!(*router.at("/users/42").unwrap().id(), "capture");
}

#[test]
fn catch_all_shadows_nothing_else() {
    let mut router = Router::new();
    router.insert(&pattern("/{*rest}"), "catch-all").unwrap();
    router.insert(&pattern("/about"), "static").unwrap();

    assert_eq!(*router.at("/about").unwrap().id(), "static");
    assert_eq!(*router.at("/about/team").unwrap().id(), "catch-all");
}

#[test]
fn probe_rejects_same_shape_conflicts() {
    let mut probe = Probe::new();
    probe.insert(&pattern("/users/{id}")).unwrap();

    let error = probe.insert(&pattern("/users/{name}")).unwrap_err();
    match error {
        InsertError::Conflict { with } => {
            assert!(with.contains("/users/") || with.contains('{'), "{with}")
        }
        other => panic!("expected a conflict, got {other:?}"),
    }
}

#[test]
fn probe_rejects_duplicate_static_routes() {
    let mut probe = Probe::new();
    probe.insert(&pattern("/about")).unwrap();
    assert!(matches!(
        probe.insert(&pattern("/about")),
        Err(InsertError::Conflict { .. })
    ));
}

#[test]
fn probe_allows_static_and_capture_overlap() {
    let mut probe = Probe::new();
    probe.insert(&pattern("/users/{id}")).unwrap();
    probe.insert(&pattern("/users/new")).unwrap();
}

#[test]
fn probe_treats_capture_and_catch_all_overlap_as_a_conflict() {
    // matchit treats a standalone parameter and a catch-all at the same
    // segment as competing shapes. Sundae follows matchit's conflict rules
    // rather than inventing a different precedence between them.
    let mut probe = Probe::new();
    probe.insert(&pattern("/files/{name}")).unwrap();
    assert!(matches!(
        probe.insert(&pattern("/files/{*rest}")),
        Err(InsertError::Conflict { .. })
    ));
}

#[test]
fn full_router_insert_reports_conflicts() {
    let mut router = Router::new();
    router.insert(&pattern("/users/{id}"), 1).unwrap();
    assert!(matches!(
        router.insert(&pattern("/users/{name}"), 2),
        Err(InsertError::Conflict { .. })
    ));
}

#[test]
fn reversed_paths_match_the_same_route() {
    let router = router();

    let posts = pattern("/users/{id}/posts");
    let path = posts.reverse(&[("id", "42")]).unwrap();
    let matched = router.at(&path).unwrap();
    assert_eq!(*matched.id(), 3);
    assert_eq!(matched.param("id"), Some("42"));

    let files = pattern("/files/{*rest}");
    let path = files.reverse(&[("rest", "docs/a.md")]).unwrap();
    let matched = router.at(&path).unwrap();
    assert_eq!(*matched.id(), 4);
    assert_eq!(matched.param("rest"), Some("docs/a.md"));
}

#[test]
fn router_is_usable_through_a_trait_object_history_like_api() {
    // Keep the API object-safe friendly for later history/glue wrappers.
    let mut router = Router::<u32>::new();
    router.insert(&pattern("/"), 1).unwrap();
    fn lookup(router: &Router<u32>, target: &str) -> Option<u32> {
        router.at(target).ok().map(|matched| *matched.id())
    }
    assert_eq!(lookup(&router, "/"), Some(1));
    assert_eq!(lookup(&router, "/nope"), None);
}
