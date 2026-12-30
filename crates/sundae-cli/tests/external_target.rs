use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_cli::{Execution, TargetRegistry, execute_with_registry};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sundae-external-test-{}-{id}", std::process::id()));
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

const FIXTURE_SCRIPT: &str = r##"#!/usr/bin/env python3
import json
import os
import sys


def send(message):
    sys.stdout.write(json.dumps(message, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def read_message():
    line = sys.stdin.readline()
    if not line:
        return None
    return json.loads(line)


def send_error(code, message, help_text=None):
    error = {"code": code, "message": message}
    if help_text is not None:
        error["help"] = help_text
    send({"type": "error", "error": error})


def load_config(raw):
    if not isinstance(raw, dict):
        return None, ("invalid_config", "target configuration must be a table", None)
    allowed = {"greeting", "fail", "mode", "tags", "port", "server"}
    for key in raw:
        if key not in allowed:
            return None, (
                "unknown_option",
                "unknown option `{}`".format(key),
                "supported options: greeting, fail, mode, tags, port, server",
            )
    greeting = raw.get("greeting", "hello")
    if not isinstance(greeting, str):
        return None, ("invalid_config", "`greeting` must be a string", None)
    fail = raw.get("fail", False)
    if not isinstance(fail, bool):
        return None, ("invalid_config", "`fail` must be a boolean", None)
    mode = raw.get("mode", "fast")
    if mode not in ("fast", "slow"):
        return None, (
            "invalid_enum",
            "option `mode` = \"{}\" is not supported".format(mode),
            "expected one of fast, slow",
        )
    tags = raw.get("tags", ["default"])
    if not isinstance(tags, list) or any(not isinstance(tag, str) for tag in tags):
        return None, ("invalid_config", "`tags` must be an array of strings", None)
    port = raw.get("port", 4321)
    if isinstance(port, bool) or not isinstance(port, int) or not (1 <= port <= 65535):
        return None, ("invalid_port", "`port` must be between 1 and 65535", None)
    server = raw.get("server", {})
    if not isinstance(server, dict):
        return None, ("invalid_config", "`server` must be a table", None)
    for key in server:
        if key not in ("host", "tags"):
            return None, (
                "unknown_option",
                "unknown server option `{}`".format(key),
                None,
            )
    host = server.get("host", "127.0.0.1")
    if not isinstance(host, str):
        return None, ("invalid_config", "`server.host` must be a string", None)
    server_tags = server.get("tags", [])
    if not isinstance(server_tags, list) or any(not isinstance(tag, str) for tag in server_tags):
        return None, ("invalid_config", "`server.tags` must be an array of strings", None)
    return {
        "greeting": greeting,
        "fail": fail,
        "mode": mode,
        "tags": tags,
        "port": port,
        "server_host": host,
        "server_tags": server_tags,
    }, None


request = read_message()
if not request or request.get("type") != "handshake":
    send_error("handshake_required", "expected handshake")
    sys.exit(0)
if request.get("protocol") != 2:
    send_error("unsupported_protocol", "only protocol 2 is supported")
    sys.exit(0)

send({
    "type": "handshake",
    "protocol": 2,
    "target": "fixture",
    "compile_target": {"kind": "host"},
    "asset_strategy": {
        "debug": {"kind": "embed"},
        "release": {"kind": "embed"},
    },
    "capabilities": ["storage", "http"],
})

while True:
    request = read_message()
    if request is None:
        break
    kind = request.get("type")
    if kind == "stop":
        break
    if kind == "build":
        req = request["request"]
        options, error = load_config(request.get("config", {}))
        if error is not None:
            send_error(*error)
            break
        send({"type": "log", "level": "info", "message": "fixture build starting"})
        if options["fail"]:
            send_error("build_failed", "fixture refused build", "set fail = false")
            break
        out_dir = req["output_dir"]
        os.makedirs(out_dir, exist_ok=True)
        artifact = os.path.join(out_dir, "artifact.txt")
        content = "{}:{}:{}".format(
            options["greeting"],
            req["profile"],
            ",".join(options["tags"]),
        )
        with open(artifact, "w", encoding="utf-8") as handle:
            handle.write(content)
        send({"type": "log", "level": "warn", "message": "fixture build finished"})
        send({
            "type": "artifacts",
            "artifacts": {
                "target": "fixture",
                "profile": req["profile"],
                "runnable": None,
                "served_directory": None,
                "assets": None,
                "outputs": [artifact],
                "metadata": {
                    "greeting": options["greeting"],
                    "mode": options["mode"],
                    "server_host": options["server_host"],
                    "server_tags": ",".join(options["server_tags"]),
                },
            },
        })
        break
    if kind == "dev":
        req = request["request"]
        options, error = load_config(request.get("config", {}))
        if error is not None:
            send_error(*error)
            break
        send({"type": "log", "level": "info", "message": "fixture dev starting"})
        if options["fail"]:
            send_error("dev_failed", "fixture refused dev", "set fail = false")
            break
        send({"type": "dev", "url": "http://127.0.0.1:4321", "runnable": None})
        while True:
            follow = read_message()
            if follow is None:
                break
            if follow.get("type") == "stop":
                marker = os.path.join(req["app_root"], "fixture-stopped.txt")
                with open(marker, "w", encoding="utf-8") as handle:
                    handle.write("stopped")
                break
        break
    send_error("unknown_request", "unknown request type")
    break
"##;

fn write_fixture(dir: &TempDir) -> PathBuf {
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let path = bin.join("sundae-target-fixture");
    fs::write(&path, FIXTURE_SCRIPT).unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).unwrap();
    bin
}

fn write_project(dir: &TempDir, target_config: &str) -> PathBuf {
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"fixture_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(
        dir.path().join("sundae.toml"),
        format!("[target.fixture]\n{target_config}"),
    )
    .unwrap();
    dir.path().join("Cargo.toml")
}

fn registry_with(bin: PathBuf) -> TargetRegistry {
    TargetRegistry::builtin().with_external_search_paths([bin])
}

#[test]
fn external_non_rust_target_builds_with_options_logs_and_artifacts() {
    let dir = TempDir::new();
    let bin = write_fixture(&dir);
    let manifest = write_project(&dir, "greeting = \"hi\"\ntags = [\"a\", \"b\"]\n");
    let registry = registry_with(bin);

    let args = vec![
        "build".to_owned(),
        "--target".to_owned(),
        "fixture".to_owned(),
        "--manifest-path".to_owned(),
        manifest.display().to_string(),
    ];
    let execution = execute_with_registry(&args, &registry).unwrap();
    let Execution::Build(report) = execution else {
        panic!("expected build execution");
    };
    assert_eq!(report.target, "fixture");
    assert_eq!(
        report
            .logs
            .iter()
            .map(|log| log.message.as_str())
            .collect::<Vec<_>>(),
        ["fixture build starting", "fixture build finished"]
    );
    assert_eq!(report.artifacts.target, "fixture");
    assert_eq!(
        report
            .artifacts
            .metadata
            .get("greeting")
            .map(String::as_str),
        Some("hi")
    );
    assert_eq!(
        report.artifacts.metadata.get("mode").map(String::as_str),
        Some("fast")
    );
    let artifact = dir.path().join("dist/fixture/artifact.txt");
    assert_eq!(report.artifacts.outputs, std::slice::from_ref(&artifact));
    assert_eq!(fs::read_to_string(artifact).unwrap(), "hi:debug:a,b");

    // Release requests forward the profile and the CLI validates enum values.
    let release = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--release".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap();
    let Execution::Build(report) = release else {
        panic!("expected release build");
    };
    assert_eq!(report.profile, sundae_cli::Profile::Release);
    assert_eq!(
        fs::read_to_string(dir.path().join("dist/fixture/artifact.txt")).unwrap(),
        "hi:release:a,b"
    );
}

#[test]
fn external_target_receives_raw_nested_config() {
    let dir = TempDir::new();
    let bin = write_fixture(&dir);
    let manifest = write_project(
        &dir,
        "greeting = \"nested\"\n\n[target.fixture.server]\nhost = \"0.0.0.0\"\ntags = [\"x\", \"y\"]\n",
    );
    let registry = registry_with(bin);

    let execution = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap();
    let Execution::Build(report) = execution else {
        panic!("expected build execution");
    };
    assert_eq!(
        report
            .artifacts
            .metadata
            .get("server_host")
            .map(String::as_str),
        Some("0.0.0.0")
    );
    assert_eq!(
        report
            .artifacts
            .metadata
            .get("server_tags")
            .map(String::as_str),
        Some("x,y")
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("dist/fixture/artifact.txt")).unwrap(),
        "nested:debug:default"
    );
}

#[test]
fn external_target_structured_errors_and_config_validation_surface_in_cli() {
    let dir = TempDir::new();
    let bin = write_fixture(&dir);
    let registry = registry_with(bin.clone());

    let manifest = write_project(&dir, "fail = true\n");
    let error = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap_err();
    assert!(error.message().contains("build_failed"), "{error}");
    assert!(error.message().contains("fixture refused build"), "{error}");
    assert_eq!(error.help_text(), Some("set fail = false"));

    // Unknown options are rejected from the external declaration before build.
    fs::write(
        dir.path().join("sundae.toml"),
        "[target.fixture]\nunknown = true\n",
    )
    .unwrap();
    let error = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap_err();
    assert!(error.message().contains("unknown option"), "{error}");
    assert!(error.message().contains("unknown"), "{error}");

    // Invalid enum values are rejected by the converted schema.
    fs::write(
        dir.path().join("sundae.toml"),
        "[target.fixture]\nmode = \"warp\"\n",
    )
    .unwrap();
    let error = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap_err();
    assert!(error.message().contains("warp"), "{error}");
    assert!(error.help_text().unwrap().contains("fast"), "{error}");
}

#[test]
fn external_target_dev_session_runs_and_cleans_up_on_stop() {
    let dir = TempDir::new();
    let bin = write_fixture(&dir);
    let manifest = write_project(&dir, "greeting = \"dev\"\n");
    let registry = registry_with(bin);

    let execution = execute_with_registry(
        &[
            "dev".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap();
    let Execution::Dev(report) = execution else {
        panic!("expected dev execution");
    };
    assert_eq!(report.target, "fixture");
    assert_eq!(report.session.url(), Some("http://127.0.0.1:4321"));
    assert!(report.session.runnable().is_none());
    assert!(
        report
            .logs
            .iter()
            .any(|log| log.message.contains("fixture dev starting"))
    );
    let marker = dir.path().join("fixture-stopped.txt");
    assert!(!marker.exists());
    report.session.stop();
    assert_eq!(fs::read_to_string(marker).unwrap(), "stopped");
}

#[test]
fn unknown_external_target_suggests_installing_executable() {
    let dir = TempDir::new();
    let manifest = write_project(&dir, "");
    let registry = TargetRegistry::builtin().with_external_search_paths([dir.path().join("bin")]);
    let error = execute_with_registry(
        &[
            "build".to_owned(),
            "--target".to_owned(),
            "fixture".to_owned(),
            "--manifest-path".to_owned(),
            manifest.display().to_string(),
        ],
        &registry,
    )
    .unwrap_err();
    assert!(error.message().contains("unknown target `fixture`"));
    assert!(error.help_text().unwrap().contains("sundae-target-fixture"));
}

#[test]
fn cli_binary_discovers_external_target_executable_on_path() {
    let dir = TempDir::new();
    let bin = write_fixture(&dir);
    let manifest = write_project(&dir, "greeting = \"path\"\n");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sundae"))
        .args([
            "build",
            "--target",
            "fixture",
            "--manifest-path",
            &manifest.display().to_string(),
        ])
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "cli failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("fixture build starting"), "{stdout}");
    assert!(stdout.contains("fixture build finished"), "{stdout}");
    assert!(stdout.contains("Built `fixture` (debug)"), "{stdout}");
    assert!(stdout.contains("artifact.txt"), "{stdout}");
    assert_eq!(
        fs::read_to_string(dir.path().join("dist/fixture/artifact.txt")).unwrap(),
        "path:debug:default"
    );
}
