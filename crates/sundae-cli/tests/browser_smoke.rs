#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_cli::{NewOptions, Template, create_project};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sundae-browser-smoke-{}-{id}", std::process::id()));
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

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf()
}

fn facade_path() -> PathBuf {
    workspace_root().join("crates").join("sundae")
}

fn tool_available(tool: &str) -> bool {
    if Path::new(tool).is_file() {
        return true;
    }
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|directory| {
                let candidate = directory.join(tool);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

#[test]
fn browser_smoke_generated_web_starter() {
    if std::env::var_os("SUNDAE_SKIP_BROWSER_SMOKE").is_some() {
        eprintln!("skipping browser smoke test: SUNDAE_SKIP_BROWSER_SMOKE is set");
        return;
    }
    for tool in ["chromium", "chromedriver", "wasm-bindgen", "python3"] {
        if !tool_available(tool) {
            eprintln!("skipping browser smoke test: `{tool}` is not available on PATH");
            return;
        }
    }

    let dir = TempDir::new();
    let project = dir.path().join("web_smoke");
    let mut options = NewOptions::new(&project);
    options.template = Template::VanillaWeb;
    options.sundae_path = Some(facade_path());
    create_project(&options).unwrap();
    let starter_manifest = project.join("Cargo.toml");

    let build = Command::new(env!("CARGO_BIN_EXE_sundae"))
        .args([
            "build",
            "--target",
            "web",
            "--manifest-path",
            &starter_manifest.display().to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "web starter build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let starter_dist = project.join("dist/web");
    assert!(starter_dist.join("index.html").is_file());

    let script = workspace_root().join("scripts/browser-smoke.py");
    let smoke = Command::new("python3")
        .arg(&script)
        .arg("--starter-dist")
        .arg(&starter_dist)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&smoke.stdout);
    let stderr = String::from_utf8_lossy(&smoke.stderr);
    assert!(
        smoke.status.success(),
        "browser smoke failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("RESULT="), "{stdout}");
    assert!(stdout.contains("\"ok\":true"), "{stdout}");
    assert!(stdout.contains("\"webglVersion\":\"webgl2\""), "{stdout}");
}
