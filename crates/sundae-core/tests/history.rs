use sundae_core::{History, HistoryEvent, MemoryHistory};

#[test]
fn starts_with_one_entry_at_the_initial_location() {
    let history = MemoryHistory::new("/start");
    assert_eq!(history.current_path(), "/start");
    assert_eq!(history.entries(), ["/start"]);
    assert_eq!(history.cursor(), 0);
}

#[test]
fn push_appends_and_truncates_the_forward_stack() {
    let mut history = MemoryHistory::new("/");
    history.push("/users");
    history.push("/users/1/posts?tab=comments#top");

    assert_eq!(
        history.entries(),
        ["/", "/users", "/users/1/posts?tab=comments#top"]
    );
    assert_eq!(history.cursor(), 2);
    assert_eq!(history.current_path(), "/users/1/posts?tab=comments#top");

    history.back();
    history.back();
    assert_eq!(history.cursor(), 0);
    assert_eq!(history.current_path(), "/");

    history.push("/login");
    assert_eq!(history.entries(), ["/", "/login"]);
    assert_eq!(history.cursor(), 1);
    assert_eq!(history.current_path(), "/login");
}

#[test]
fn replace_changes_only_the_current_entry() {
    let mut history = MemoryHistory::new("/a");
    history.push("/b");
    history.back();
    assert_eq!(history.current_path(), "/a");

    history.replace("/renamed");
    assert_eq!(history.entries(), ["/renamed", "/b"]);
    assert_eq!(history.cursor(), 0);
    assert_eq!(history.current_path(), "/renamed");

    history.forward();
    assert_eq!(history.current_path(), "/b");
}

#[test]
fn back_and_forward_emit_events_and_respect_bounds() {
    let mut history = MemoryHistory::new("/a");
    history.push("/b");
    history.push("/c");
    assert!(history.take_events().is_empty());

    history.back();
    assert_eq!(history.cursor(), 1);
    assert_eq!(
        history.take_events(),
        [HistoryEvent {
            location: "/b".into()
        }]
    );

    history.back();
    history.back(); // already at the first entry
    assert_eq!(history.cursor(), 0);
    assert_eq!(
        history.take_events(),
        [HistoryEvent {
            location: "/a".into()
        }]
    );

    history.forward();
    history.forward();
    history.forward(); // already at the last entry
    assert_eq!(history.cursor(), 2);
    assert_eq!(
        history.take_events(),
        [
            HistoryEvent {
                location: "/b".into()
            },
            HistoryEvent {
                location: "/c".into()
            },
        ]
    );
}

#[test]
fn external_navigation_truncates_forward_history_and_emits_an_event() {
    let mut history = MemoryHistory::new("/a");
    history.push("/b");
    history.back();

    history.external_navigation("/external?x=1#frag");
    assert_eq!(history.entries(), ["/a", "/external?x=1#frag"]);
    assert_eq!(history.cursor(), 1);
    assert_eq!(history.current_path(), "/external?x=1#frag");
    assert_eq!(
        history.take_events(),
        [
            HistoryEvent {
                location: "/a".into()
            },
            HistoryEvent {
                location: "/external?x=1#frag".into()
            },
        ]
    );
}

#[test]
fn history_is_object_safe() {
    let mut history: Box<dyn History> = Box::new(MemoryHistory::new("/start"));
    assert_eq!(history.current_path(), "/start");

    history.push("/next");
    history.replace("/replaced");
    assert_eq!(history.current_path(), "/replaced");

    history.back();
    assert_eq!(history.current_path(), "/start");
    history.forward();
    assert_eq!(history.current_path(), "/replaced");
}
