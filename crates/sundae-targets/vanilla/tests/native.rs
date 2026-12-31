use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_core::{Asset, AssetSource, AssetStrategy, Cwd, Dimensions, Driver};
use sundae_target::{BundleRequest, Profile, Target};
use sundae_vanilla_target::{NativeDriver, NativeTarget};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("sundae-native-test-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn native_driver_tracks_stack_and_events() {
    let mut driver = NativeDriver::new("/");
    driver.push("/notes");
    driver.push("/notes/2");
    driver.back();
    let events = driver.take_events();
    assert!(!events.is_empty());
    driver.external_navigation("/about");
    assert!(
        driver
            .take_events()
            .iter()
            .any(|event| event.location == "/about")
    );
    let memory = driver.into_memory();
    assert_eq!(memory.current_path(), "/about");
}

#[test]
fn cwd_asset_strategy_resolves_relative_to_working_directory() {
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
        Cwd.resolve(&asset),
        AssetSource::Path(PathBuf::from("assets/logo.png"))
    );
}

#[test]
fn target_identity_and_validation() {
    let target = NativeTarget::default();
    assert_eq!(target.name(), "vanilla");
    let dir = temp_dir();
    let manifest = dir.join("Cargo.toml");
    let request = BundleRequest::new("vanilla", &dir, dir.join("dist"), &manifest, Profile::Debug);
    assert!(target.validate(&request).is_err());
    std::fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    assert!(target.validate(&request).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}
