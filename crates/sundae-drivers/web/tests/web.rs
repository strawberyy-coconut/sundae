use sundae::History;
use sundae_web_driver::{MemoryHistoryBackend, WebHistory};

#[test]
fn web_history_tracks_browser_history() {
    let mut history = WebHistory::new(MemoryHistoryBackend::new("/"));
    history.push("/notes");
    history.push("/notes/2");
    assert_eq!(history.current_path(), "/notes/2");
    history.back();
    let events = history.take_events();
    assert!(events.iter().any(|event| event.location == "/notes"));
    history.replace("/about");
    assert_eq!(history.current_path(), "/about");
}
