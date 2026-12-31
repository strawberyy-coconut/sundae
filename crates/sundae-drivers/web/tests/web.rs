use sundae::History;
use sundae_driver::{BundleRequest, CompileTargetRequirement, Driver, Profile};
use sundae_web_driver::{MemoryHistoryBackend, WebDriver, WebHistory};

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

#[test]
fn web_driver_declares_wasm_requirement_and_validates_manifest() {
    let driver = WebDriver::new();
    assert_eq!(driver.name(), "web");
    assert_eq!(
        driver.compile_target(),
        CompileTargetRequirement::Exact("wasm32-unknown-unknown")
    );
    let dir = std::env::temp_dir().join(format!("sundae-web-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("Cargo.toml");
    let request = BundleRequest::new("web", &dir, dir.join("dist"), &manifest, Profile::Debug);
    assert!(driver.validate(&request).is_err());
    std::fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    assert!(driver.validate(&request).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}
