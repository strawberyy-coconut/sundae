use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_cli::{
    Execution, NewOptions, TargetRegistry, Template, create_project, execute, execute_with_registry,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sundae-cli-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn facade_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("sundae")
}

fn sundae_bin() -> &'static str {
    env!("CARGO_BIN_EXE_sundae")
}

#[test]
fn new_generates_vanilla_and_vanilla_web_projects() {
    let dir = TempDir::new();
    let native_root = dir.path().join("my_app");
    let mut options = NewOptions::new(&native_root);
    options.template = Template::Vanilla;
    options.sundae_path = Some(facade_path());
    let report = create_project(&options).unwrap();
    assert_eq!(report.package_name, "my_app");
    assert_eq!(report.template, Template::Vanilla);
    for relative in [
        "Cargo.toml",
        "sundae.toml",
        "src/main.rs",
        "src/routes.rs",
        "assets/README.txt",
        "README.md",
        ".gitignore",
    ] {
        assert!(native_root.join(relative).is_file(), "{relative}");
    }
    let cargo = fs::read_to_string(native_root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"my_app\""), "{cargo}");
    assert!(cargo.contains("sundae = { path = "), "{cargo}");
    assert!(
        cargo.contains("sundae-vanilla-target = { path = "),
        "{cargo}"
    );
    assert!(cargo.contains("sundae-web-target = { path = "), "{cargo}");
    assert!(
        cargo.contains("[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]"),
        "{cargo}"
    );
    assert!(
        cargo.contains("[target.'cfg(target_arch = \"wasm32\")'.dependencies]"),
        "{cargo}"
    );
    assert!(!cargo.contains("default-features = false"), "{cargo}");
    let manifest = fs::read_to_string(native_root.join("sundae.toml")).unwrap();
    assert!(manifest.contains("[app]"), "{manifest}");
    assert!(manifest.contains("assets = \"assets\""), "{manifest}");
    assert!(manifest.contains("[target.vanilla]"), "{manifest}");
    assert!(manifest.contains("window_title = \"my app\""), "{manifest}");
    assert!(!manifest.contains("[target.web]"), "{manifest}");
    let routes = fs::read_to_string(native_root.join("src/routes.rs")).unwrap();
    assert!(routes.contains("sundae::routes!"), "{routes}");
    assert!(routes.contains("shared = Shared;"), "{routes}");
    assert!(routes.contains("domain counter = counter;"), "{routes}");
    assert!(routes.contains("sundae::widget"), "{routes}");
    assert!(!routes.contains("Capabilities"), "{routes}");
    assert!(routes.contains("\"/\" => home::Page"), "{routes}");
    let main = fs::read_to_string(native_root.join("src/main.rs")).unwrap();
    assert!(
        main.contains("sundae_vanilla_target::run_app::<routes::App>()"),
        "{main}"
    );
    assert!(
        main.contains("sundae_web_target::run_app::<routes::App>()"),
        "{main}"
    );
    // Platform host loops live in the target crates, not in generated apps.
    assert!(!main.contains("fn boot"), "{main}");
    assert!(!main.contains("update_with_driver"), "{main}");
    assert!(!main.contains("run_with_subscription"), "{main}");
    assert!(!main.contains("--headless"), "{main}");
    assert!(main.lines().count() <= 20, "{main}");

    let web_root = dir.path().join("web_app");
    let mut web_options = NewOptions::new(&web_root);
    web_options.template = Template::VanillaWeb;
    web_options.name = Some("web-app".to_owned());
    web_options.sundae_path = Some(facade_path());
    let web_report = create_project(&web_options).unwrap();
    assert_eq!(web_report.package_name, "web-app");
    let web_manifest = fs::read_to_string(web_root.join("sundae.toml")).unwrap();
    assert!(web_manifest.contains("[target.vanilla]"), "{web_manifest}");
    assert!(web_manifest.contains("[target.web]"), "{web_manifest}");
    assert!(
        web_manifest.contains("title = \"web app\""),
        "{web_manifest}"
    );
    assert!(
        web_manifest.contains("public_path = \"/\""),
        "{web_manifest}"
    );
    let web_cargo = fs::read_to_string(web_root.join("Cargo.toml")).unwrap();
    assert!(web_cargo.contains("name = \"web-app\""), "{web_cargo}");

    // Existing non-empty directories are refused.
    let error = create_project(&options).unwrap_err();
    assert!(error.message().contains("already exists and is not empty"));

    // Invalid package names and templates are diagnosed.
    let mut bad = NewOptions::new(dir.path().join("bad"));
    bad.name = Some("1bad".to_owned());
    assert!(
        create_project(&bad)
            .unwrap_err()
            .message()
            .contains("invalid package name")
    );
    let error = execute(&[
        "new".to_owned(),
        dir.path().join("x").display().to_string(),
        "--template".to_owned(),
        "unknown".to_owned(),
    ])
    .unwrap_err();
    assert!(error.message().contains("unknown template `unknown`"));
    assert_eq!(Template::parse("vanilla-web"), Some(Template::VanillaWeb));
}

#[test]
fn binary_help_version_and_new_errors() {
    let output = Command::new(sundae_bin())
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("sundae "), "{stdout}");

    let output = Command::new(sundae_bin()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("sundae new"), "{stdout}");
    assert!(stdout.contains("sundae build"), "{stdout}");
    assert!(stdout.contains("sundae dev"), "{stdout}");

    let output = Command::new(sundae_bin())
        .args(["new", "/tmp/whatever", "--template", "bad"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("unknown template `bad`"), "{stderr}");
}

#[test]
fn generated_vanilla_project_builds_runs_and_rebuilds_incrementally_and_dev_starts() {
    let dir = TempDir::new();
    let project = dir.path().join("starter_app");

    let output = Command::new(sundae_bin())
        .args([
            "new",
            &project.display().to_string(),
            "--template",
            "vanilla",
            "--sundae-path",
            &facade_path().display().to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "new failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Created `vanilla` project `starter_app`")
    );

    let manifest = project.join("Cargo.toml");
    let output = Command::new(sundae_bin())
        .args(["build", "--manifest-path", &manifest.display().to_string()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Built `vanilla` (debug)"), "{stdout}");

    let binary_name = if cfg!(windows) {
        "starter_app.exe"
    } else {
        "starter_app"
    };
    let binary = project.join("dist/vanilla/build/debug").join(binary_name);
    assert!(binary.is_file(), "missing binary {}", binary.display());
    let run = Command::new(&binary).arg("--headless").output().unwrap();
    assert!(
        run.status.success(),
        "headless run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "resolved /");

    // When a display is available, the native starter must open a live window.
    if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut child = Command::new(&binary)
            .env("SUNDAE_WINDOW_TITLE", "Sundae Smoke")
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        match child.try_wait().unwrap() {
            Some(status) => panic!("native starter window exited early with {status}"),
            None => {
                if let Ok(output) = Command::new("xwininfo").args(["-root", "-tree"]).output() {
                    let windows = String::from_utf8_lossy(&output.stdout);
                    assert!(
                        windows.contains("Sundae Smoke"),
                        "native starter window title missing:\n{windows}"
                    );
                }
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    // Incremental edit rebuilds and runs.
    let main_path = project.join("src/main.rs");
    let original = fs::read_to_string(&main_path).unwrap();
    fs::write(&main_path, format!("{original}// incremental edit\n")).unwrap();
    let output = Command::new(sundae_bin())
        .args(["build", "--manifest-path", &manifest.display().to_string()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "incremental build failed:\nstderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Library dev orchestration starts the native supervisor session.
    let registry = TargetRegistry::builtin();
    let args = vec![
        "dev".to_owned(),
        "--manifest-path".to_owned(),
        manifest.display().to_string(),
    ];
    let execution = execute_with_registry(&args, &registry).unwrap();
    match execution {
        Execution::Dev(report) => {
            assert_eq!(report.target, "vanilla");
            assert!(
                report
                    .logs
                    .iter()
                    .any(|log| log.message.contains("for development"))
            );
            assert!(
                report
                    .logs
                    .iter()
                    .any(|log| log.message.contains("supervisor"))
            );
            assert!(report.session.runnable().is_none());
            assert!(report.session.url().is_none());
            report.session.stop();
        }
        _ => panic!("expected dev execution"),
    }
}

#[test]
fn generated_vanilla_web_project_builds_for_vanilla_and_web() {
    let dir = TempDir::new();
    let project = dir.path().join("web_starter");
    let mut options = NewOptions::new(&project);
    options.template = Template::VanillaWeb;
    options.sundae_path = Some(facade_path());
    create_project(&options).unwrap();
    let manifest = project.join("Cargo.toml");

    let output = Command::new(sundae_bin())
        .args([
            "build",
            "--target",
            "web",
            "--manifest-path",
            &manifest.display().to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "web build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Built `web` (debug)"), "{stdout}");
    let dist = project.join("dist/web");
    assert!(dist.join("index.html").is_file());
    assert!(dist.join("bootstrap.js").is_file());
    assert!(dist.join("web_starter.wasm").is_file());
    assert!(dist.join("assets-manifest.json").is_file());
    assert!(
        fs::read(dist.join("web_starter.wasm"))
            .unwrap()
            .starts_with(b"\0asm")
    );
    assert!(
        dist.join("web_starter.js").is_file(),
        "wasm-bindgen JS glue should be staged"
    );
    let glue = fs::read_to_string(dist.join("web_starter.js")).unwrap();
    assert!(
        glue.contains("wasm_bindgen") || glue.contains("WebAssembly"),
        "{glue}"
    );
    assert!(dist.join("web_starter_bg.wasm").is_file());
}

#[test]
fn cli_build_rejects_invalid_target_configuration_before_cargo() {
    let dir = TempDir::new();
    let project = dir.path().join("bad_config");
    let mut options = NewOptions::new(&project);
    options.sundae_path = Some(facade_path());
    create_project(&options).unwrap();
    fs::write(
        project.join("sundae.toml"),
        "[app]\nassets = \"assets\"\n\n[target.vanilla]\nwindow_title = 42\n",
    )
    .unwrap();
    let error = execute(&[
        "build".to_owned(),
        "--manifest-path".to_owned(),
        project.join("Cargo.toml").display().to_string(),
    ])
    .unwrap_err();
    assert!(
        error
            .message()
            .contains("invalid [target.vanilla] configuration"),
        "{error}"
    );
    assert!(error.message().contains("invalid type"), "{error}");
    assert!(
        !project.join("dist").exists(),
        "cargo must not run on invalid config"
    );
}
