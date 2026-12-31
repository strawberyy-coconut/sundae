use sundae::History;
use sundae_vanilla_driver::NativeHistory;

#[test]
fn native_history_tracks_stack_and_events() {
    let mut history = NativeHistory::new("/");
    history.push("/notes");
    history.push("/notes/2");
    history.back();
    let events = history.take_events();
    assert!(!events.is_empty());
    history.external_navigation("/about");
    assert!(
        history
            .take_events()
            .iter()
            .any(|event| event.location == "/about")
    );
    let memory = history.into_memory();
    assert_eq!(memory.current_path(), "/about");
}
