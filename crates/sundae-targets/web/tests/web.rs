use sundae_core::{Asset, AssetSource, AssetStrategy, Dimensions, Driver};
use sundae_target::{BundleRequest, CompileTargetRequirement, Profile, Target};
use sundae_web_target::{MemoryHistoryBackend, Url, WebDriver, WebTarget};

#[test]
fn web_driver_tracks_browser_history() {
    let mut driver = WebDriver::new(MemoryHistoryBackend::new("/"));
    driver.push("/notes");
    driver.push("/notes/2");
    assert_eq!(driver.current_path(), "/notes/2");
    driver.back();
    let events = driver.take_events();
    assert!(events.iter().any(|event| event.location == "/notes"));
    driver.replace("/about");
    assert_eq!(driver.current_path(), "/about");
}

#[test]
fn url_asset_strategy_resolves_logical_paths() {
    let asset = Asset::new(
        "/assets/logo.png",
        "/abs/assets/logo.png",
        "image/png",
        "abc",
        Some(Dimensions {
            width: 4,
            height: 3,
        }),
    );
    assert_eq!(
        Url::new("").resolve(&asset),
        AssetSource::Url("/assets/logo.png".to_owned())
    );
    assert_eq!(
        Url::new("/app").resolve(&asset),
        AssetSource::Url("/app/assets/logo.png".to_owned())
    );
}

#[test]
fn web_target_declares_wasm_requirement_and_validates_manifest() {
    let target = WebTarget::new();
    assert_eq!(target.name(), "web");
    assert_eq!(
        target.compile_target(),
        CompileTargetRequirement::Exact("wasm32-unknown-unknown")
    );
    let dir = std::env::temp_dir().join(format!("sundae-web-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("Cargo.toml");
    let request = BundleRequest::new("web", &dir, dir.join("dist"), &manifest, Profile::Debug);
    assert!(target.validate(&request).is_err());
    std::fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    assert!(target.validate(&request).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}
