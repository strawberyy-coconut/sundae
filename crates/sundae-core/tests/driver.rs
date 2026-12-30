use sundae_core::{Driver, HistoryEvent, MemoryDriver};

#[test]
fn starts_with_one_entry_at_the_initial_location() {
    let driver = MemoryDriver::new("/start");
    assert_eq!(driver.current_path(), "/start");
    assert_eq!(driver.entries(), ["/start"]);
    assert_eq!(driver.cursor(), 0);
}

#[test]
fn push_appends_and_truncates_the_forward_stack() {
    let mut driver = MemoryDriver::new("/");
    driver.push("/users");
    driver.push("/users/1/posts?tab=comments#top");

    assert_eq!(
        driver.entries(),
        ["/", "/users", "/users/1/posts?tab=comments#top"]
    );
    assert_eq!(driver.cursor(), 2);
    assert_eq!(driver.current_path(), "/users/1/posts?tab=comments#top");

    driver.back();
    driver.back();
    assert_eq!(driver.cursor(), 0);
    assert_eq!(driver.current_path(), "/");

    driver.push("/login");
    assert_eq!(driver.entries(), ["/", "/login"]);
    assert_eq!(driver.cursor(), 1);
    assert_eq!(driver.current_path(), "/login");
}

#[test]
fn replace_changes_only_the_current_entry() {
    let mut driver = MemoryDriver::new("/a");
    driver.push("/b");
    driver.back();
    assert_eq!(driver.current_path(), "/a");

    driver.replace("/renamed");
    assert_eq!(driver.entries(), ["/renamed", "/b"]);
    assert_eq!(driver.cursor(), 0);
    assert_eq!(driver.current_path(), "/renamed");

    driver.forward();
    assert_eq!(driver.current_path(), "/b");
}

#[test]
fn back_and_forward_emit_events_and_respect_bounds() {
    let mut driver = MemoryDriver::new("/a");
    driver.push("/b");
    driver.push("/c");
    assert!(driver.take_events().is_empty());

    driver.back();
    assert_eq!(driver.cursor(), 1);
    assert_eq!(
        driver.take_events(),
        [HistoryEvent {
            location: "/b".into()
        }]
    );

    driver.back();
    driver.back(); // already at the first entry
    assert_eq!(driver.cursor(), 0);
    assert_eq!(
        driver.take_events(),
        [HistoryEvent {
            location: "/a".into()
        }]
    );

    driver.forward();
    driver.forward();
    driver.forward(); // already at the last entry
    assert_eq!(driver.cursor(), 2);
    assert_eq!(
        driver.take_events(),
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
    let mut driver = MemoryDriver::new("/a");
    driver.push("/b");
    driver.back();

    driver.external_navigation("/external?x=1#frag");
    assert_eq!(driver.entries(), ["/a", "/external?x=1#frag"]);
    assert_eq!(driver.cursor(), 1);
    assert_eq!(driver.current_path(), "/external?x=1#frag");
    assert_eq!(
        driver.take_events(),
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
fn driver_is_object_safe() {
    let mut driver: Box<dyn Driver> = Box::new(MemoryDriver::new("/start"));
    assert_eq!(driver.current_path(), "/start");

    driver.push("/next");
    driver.replace("/replaced");
    assert_eq!(driver.current_path(), "/replaced");

    driver.back();
    assert_eq!(driver.current_path(), "/start");
    driver.forward();
    assert_eq!(driver.current_path(), "/replaced");
}
