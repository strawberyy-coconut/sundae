use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae::History;
use sundae_driver::{BundleRequest, Driver, Profile};
use sundae_vanilla_driver::{NativeHistory, VanillaDriver};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("sundae-native-test-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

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

#[test]
fn driver_identity_and_validation() {
    let driver = VanillaDriver::default();
    assert_eq!(driver.name(), "vanilla");
    let dir = temp_dir();
    let manifest = dir.join("Cargo.toml");
    let request = BundleRequest::new("vanilla", &dir, dir.join("dist"), &manifest, Profile::Debug);
    assert!(driver.validate(&request).is_err());
    std::fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    assert!(driver.validate(&request).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}
