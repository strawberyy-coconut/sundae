use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sundae_build::Config as BuildConfig;
use sundae_core::AssetStrategy;
use sundae_target::{
    BuildCtx, BuildRequest, Capability, CaptureLogger, CompileTargetRequirement, DevCtx, Profile,
    ReloadBus, Target, ValidationError, validate_target,
};
use sundae_web_target::{DevServer, WebTarget};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "sundae-web-target-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(self.0.join("target"));
    }
}

fn request(root: &Path, profile: Profile) -> BuildRequest {
    BuildRequest::new(
        "web",
        root,
        root.join("dist"),
        root.join("Cargo.toml"),
        profile,
    )
    .with_host_triple("x86_64-unknown-linux-gnu")
}

fn write_demo_crate(dir: &TempDir) {
    dir.write(
        "Cargo.toml",
        r#"
[package]
name = "web_demo"
version = "0.1.0"
edition = "2021"
"#,
    );
    dir.write("src/main.rs", "fn main() {}\n");
    dir.write("assets/static.txt", "static");
    dir.write(
        "sundae.toml",
        r#"
[app]
assets = "assets"

[[hooks]]
name = "gen"
outputs = ["assets/generated/hook.txt"]
build = ["sh", "-c", "printf hook > assets/generated/hook.txt"]

[target.web]
title = "Web Demo"
public_path = "/app"
"#,
    );
}

fn http_request(addr: SocketAddr, method: &str, path: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let headers = String::from_utf8_lossy(&response[..split]);
    let status = headers
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (status, response[split + 4..].to_vec())
}

fn parse_url(url: &str) -> SocketAddr {
    url.strip_prefix("http://")
        .unwrap()
        .parse::<SocketAddr>()
        .unwrap()
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[test]
fn target_metadata_and_validation() {
    let target = WebTarget::new();
    assert_eq!(target.name(), "web");
    assert_eq!(
        target.compile_target(),
        CompileTargetRequirement::Exact("wasm32-unknown-unknown")
    );
    assert!(matches!(
        target.asset_strategy(Profile::Release),
        AssetStrategy::HashedUrl { .. }
    ));
    assert!(target.capabilities().contains(&Capability::HashedUrlAssets));
    assert!(target.capabilities().contains(&Capability::Storage));
    assert!(target.capabilities().contains(&Capability::Http));

    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    let host = request(dir.path(), Profile::Debug);
    let error = validate_target(&target, &host, None).unwrap_err();
    assert!(matches!(error, ValidationError::Target(_)));
    let text = error.to_string();
    assert!(text.contains("requires the `wasm32-unknown-unknown` compilation target"));
    assert!(text.contains("found `x86_64-unknown-linux-gnu`"));
    assert!(text.contains("help: use `sundae build --target web`"));

    let wasm = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &wasm, None).unwrap();
    assert!(options.table().is_empty());

    let raw: toml::Value = toml::from_str(
        "dev_port = 9321\ntitle = \"Docs\"\npublic_path = \"/app\"\nfeatures = [\"web\"]\n",
    )
    .unwrap();
    let options = validate_target(&target, &wasm, Some(&raw)).unwrap();
    assert_eq!(
        options
            .table()
            .get("dev_port")
            .and_then(toml::Value::as_integer),
        Some(9321)
    );
    assert_eq!(
        options.table().get("title").and_then(toml::Value::as_str),
        Some("Docs")
    );

    let bad: toml::Value = toml::from_str("dev_port = 70000").unwrap();
    let error = validate_target(&target, &wasm, Some(&bad)).unwrap_err();
    assert!(error.to_string().contains("between 1 and 65535"));

    let unknown: toml::Value = toml::from_str("extra = true").unwrap();
    let error = validate_target(&target, &wasm, Some(&unknown)).unwrap_err();
    assert!(error.to_string().contains("unknown field `extra`"));
}

#[test]
fn dev_server_serves_static_files_source_assets_and_reload_generation() {
    let root = TempDir::new();
    let source = TempDir::new();
    root.write("index.html", "<h1>root-index</h1>");
    root.write("assets/hashed.txt", "hashed");
    source.write("assets/dev.txt", "dev-asset");

    let bus = ReloadBus::new();
    let server = DevServer::start(
        root.path(),
        Some(source.path().to_path_buf()),
        "127.0.0.1",
        0,
        bus.clone(),
    )
    .unwrap();
    let addr = server.local_addr();
    assert_eq!(server.url(), format!("http://{addr}"));

    let (status, body) = http_request(addr, "GET", "/");
    assert_eq!(status, 200);
    assert_eq!(body, b"<h1>root-index</h1>");

    let (status, body) = http_request(addr, "GET", "/assets/hashed.txt");
    assert_eq!(status, 200);
    assert_eq!(body, b"hashed");

    let (status, body) = http_request(addr, "GET", "/assets/dev.txt");
    assert_eq!(status, 200);
    assert_eq!(body, b"dev-asset");

    let (status, body) = http_request(addr, "GET", "/__sundae/reload");
    assert_eq!(status, 200);
    assert_eq!(body, b"0");
    assert_eq!(bus.notify(), 1);
    let (status, body) = http_request(addr, "GET", "/__sundae/reload");
    assert_eq!(status, 200);
    assert_eq!(body, b"1");

    let (status, body) = http_request(addr, "HEAD", "/");
    assert_eq!(status, 200);
    assert!(body.is_empty());

    // Direct loads of client-side routes fall back to the hosting document.
    let (status, body) = http_request(addr, "GET", "/about");
    assert_eq!(status, 200);
    assert_eq!(body, b"<h1>root-index</h1>");
    let (status, body) = http_request(addr, "HEAD", "/notes/2");
    assert_eq!(status, 200);
    assert!(body.is_empty());

    let (status, _) = http_request(addr, "GET", "/missing.txt");
    assert_eq!(status, 404);
    let (status, _) = http_request(addr, "GET", "/../secret");
    assert_eq!(status, 400);
    let (status, _) = http_request(addr, "POST", "/");
    assert_eq!(status, 405);

    server.stop();
    let mut connections = 0;
    for _ in 0..50 {
        if TcpStream::connect(addr).is_err() {
            break;
        }
        connections += 1;
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(connections < 50, "dev server still accepting after stop");
}

#[test]
fn builds_self_contained_wasm_distribution_with_assets_and_hosting_shell() {
    let dir = TempDir::new();
    write_demo_crate(&dir);

    let target = WebTarget::new();
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request =
        request(dir.path(), Profile::Release).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let artifacts = target.build(&mut ctx).unwrap();

    assert_eq!(artifacts.target, "web");
    assert_eq!(artifacts.profile, Profile::Release);
    assert!(artifacts.runnable.is_none());
    assert_eq!(artifacts.served_directory, Some(dir.path().join("dist")));
    assert_eq!(
        artifacts.metadata.get("package").map(String::as_str),
        Some("web_demo")
    );
    assert_eq!(
        artifacts.metadata.get("wasm").map(String::as_str),
        Some("web_demo.wasm")
    );
    assert_eq!(
        artifacts.metadata.get("title").map(String::as_str),
        Some("Web Demo")
    );
    assert_eq!(
        artifacts.metadata.get("public_path").map(String::as_str),
        Some("/app")
    );
    assert_eq!(
        artifacts.metadata.get("hooks").map(String::as_str),
        Some("gen")
    );

    let dist = dir.path().join("dist");
    let html = fs::read_to_string(dist.join("index.html")).unwrap();
    assert!(html.contains("<title>Web Demo</title>"));
    assert!(html.contains("id=\"sundae-canvas\""));
    assert!(html.contains("src=\"/app/bootstrap.js\""));
    let bootstrap = fs::read_to_string(dist.join("bootstrap.js")).unwrap();
    assert!(bootstrap.contains("new URL(\"./web_demo.wasm\", import.meta.url)"));
    assert!(bootstrap.contains("\"/__sundae/reload\""));
    assert!(bootstrap.contains("WebAssembly.instantiateStreaming"));

    let wasm = fs::read(dist.join("web_demo.wasm")).unwrap();
    assert!(wasm.starts_with(b"\0asm"));
    assert!(artifacts.outputs.contains(&dist.join("web_demo.wasm")));

    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(dist.join("assets-manifest.json")).unwrap()).unwrap();
    let logics: Vec<&str> = manifest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["logical"].as_str().unwrap())
        .collect();
    assert_eq!(logics, ["/assets/generated/hook.txt", "/assets/static.txt"]);
    let entries = manifest["entries"].as_array().unwrap();
    for entry in entries {
        let emitted = entry["emitted"].as_str().unwrap();
        let hash = entry["hash"].as_str().unwrap();
        assert!(emitted.contains(hash));
        assert!(dist.join("assets").join(emitted).is_file());
    }
    assert!(artifacts.assets.is_some());
    assert!(logger.messages().contains(&"building web target"));
    assert_eq!(
        fs::read_to_string(dir.path().join("assets/generated/hook.txt")).unwrap(),
        "hook"
    );

    // No staging/backup directories are left next to the distribution.
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("staging") || name.contains("backup"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn failed_rebuild_preserves_last_successful_output() {
    let dir = TempDir::new();
    write_demo_crate(&dir);

    let target = WebTarget::new();
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();
    let mut logger = CaptureLogger::new();
    {
        let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
        target.build(&mut ctx).unwrap();
    }
    let good_html = fs::read(dir.path().join("dist/index.html")).unwrap();
    let good_wasm = fs::read(dir.path().join("dist/web_demo.wasm")).unwrap();

    dir.write("src/main.rs", "fn main() { this is not valid rust }\n");
    {
        let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
        let error = target.build(&mut ctx).unwrap_err();
        assert!(
            error
                .message()
                .contains("cargo build for target `web` failed"),
            "{error}"
        );
    }
    assert_eq!(
        fs::read(dir.path().join("dist/index.html")).unwrap(),
        good_html
    );
    assert_eq!(
        fs::read(dir.path().join("dist/web_demo.wasm")).unwrap(),
        good_wasm
    );
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("staging") || name.contains("backup"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn dev_session_serves_built_site_and_stops_with_session() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        r#"
[package]
name = "dev_demo"
version = "0.1.0"
edition = "2021"
"#,
    );
    dir.write("src/main.rs", "fn main() {}\n");
    let port = free_port();
    dir.write(
        "sundae.toml",
        &format!("[target.web]\ndev_port = {port}\ntitle = \"Dev Demo\"\n"),
    );

    let target = WebTarget::new();
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();

    let mut logger = CaptureLogger::new();
    let bus = ReloadBus::new();
    let session = {
        let mut ctx =
            DevCtx::new(&request, &config, &options, &mut logger).with_reload(bus.clone());
        target.dev(&mut ctx).unwrap()
    };
    let url = session.url().unwrap().to_owned();
    assert!(
        url.starts_with(&format!("http://127.0.0.1:{port}")),
        "{url}"
    );
    let addr = parse_url(&url);

    let (status, body) = http_request(addr, "GET", "/");
    assert_eq!(status, 200);
    let html = String::from_utf8(body).unwrap();
    assert!(html.contains("<title>Dev Demo</title>"));
    assert!(html.contains("sundae-canvas"));

    let (status, body) = http_request(addr, "GET", "/dev_demo.wasm");
    assert_eq!(status, 200);
    assert!(body.starts_with(b"\0asm"));

    let (status, body) = http_request(addr, "GET", "/__sundae/reload");
    assert_eq!(status, 200);
    assert_eq!(body, b"0");
    bus.notify();
    let (_, body) = http_request(addr, "GET", "/__sundae/reload");
    assert_eq!(body, b"1");

    session.stop();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && TcpStream::connect(addr).is_ok() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(TcpStream::connect(addr).is_err());
    assert!(
        logger
            .messages()
            .contains(&"building web target for development")
    );
}

#[test]
fn workspace_manifest_requires_package_option() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        "[workspace]\nmembers = []\nresolver = \"2\"\n",
    );
    let target = WebTarget::new();
    let config = BuildConfig::parse("").unwrap();
    let request = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, None).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let error = target.build(&mut ctx).unwrap_err();
    assert!(
        error
            .message()
            .contains("could not determine a package name")
    );
    assert!(error.help_text().unwrap().contains("`package`"));
}

#[cfg(unix)]
fn write_fake_wasm_bindgen(dir: &TempDir, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.path().join("fake-wasm-bindgen.sh");
    fs::write(&path, body).unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn wasm_bindgen_cli_stages_js_glue_and_backing_wasm() {
    let dir = TempDir::new();
    write_demo_crate(&dir);
    let script = write_fake_wasm_bindgen(
        &dir,
        r#"#!/bin/sh
set -eu
out_dir=""
out_name=""
last=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --out-dir) out_dir="$2"; shift 2;;
    --out-name) out_name="$2"; shift 2;;
    --target) shift 2;;
    --no-typescript) shift;;
    *) last="$1"; shift;;
  esac
done
mkdir -p "$out_dir"
printf 'export default async function init() {}\n' > "$out_dir/$out_name.js"
cp "$last" "$out_dir/${out_name}_bg.wasm"
"#,
    );
    let target = WebTarget::new().with_wasm_bindgen_program(&script);
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request =
        request(dir.path(), Profile::Release).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let artifacts = target.build(&mut ctx).unwrap();

    let dist = dir.path().join("dist");
    let glue = dist.join("web_demo.js");
    let wasm = dist.join("web_demo_bg.wasm");
    assert!(glue.is_file());
    assert!(wasm.is_file());
    assert!(
        fs::read_to_string(&glue)
            .unwrap()
            .contains("export default async function init")
    );
    assert!(fs::read(wasm).unwrap().starts_with(b"\0asm"));
    assert!(artifacts.outputs.contains(&glue));
    assert!(artifacts.outputs.contains(&dist.join("web_demo_bg.wasm")));
    assert!(artifacts.outputs.contains(&dist.join("web_demo.wasm")));
    assert_eq!(
        artifacts.metadata.get("wasm_bindgen").map(String::as_str),
        Some("true")
    );
    assert!(
        logger
            .messages()
            .contains(&"generated wasm-bindgen browser JS glue")
    );
    let bootstrap = fs::read_to_string(dist.join("bootstrap.js")).unwrap();
    assert!(bootstrap.contains("./web_demo.js"));
    assert!(bootstrap.contains("bindgen.default()"));
}

#[test]
fn missing_wasm_bindgen_cli_falls_back_to_raw_wasm() {
    let dir = TempDir::new();
    write_demo_crate(&dir);
    let missing = dir.path().join("missing-wasm-bindgen");
    let target = WebTarget::new().with_wasm_bindgen_program(&missing);
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let artifacts = target.build(&mut ctx).unwrap();

    let dist = dir.path().join("dist");
    assert!(dist.join("web_demo.wasm").is_file());
    assert!(!dist.join("web_demo.js").exists());
    assert_eq!(
        artifacts.metadata.get("wasm_bindgen").map(String::as_str),
        Some("false")
    );
    assert!(
        logger
            .messages()
            .contains(&"wasm-bindgen CLI not found; emitted raw wasm fallback without JS glue")
    );
}

#[cfg(unix)]
#[test]
fn wasm_bindgen_cli_failure_is_reported_without_publishing_a_broken_site() {
    let dir = TempDir::new();
    write_demo_crate(&dir);
    let script = write_fake_wasm_bindgen(
        &dir,
        r#"#!/bin/sh
echo "bindgen exploded" >&2
exit 42
"#,
    );
    let target = WebTarget::new().with_wasm_bindgen_program(&script);
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&target, &request, config.target.get("web")).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let error = target.build(&mut ctx).unwrap_err();
    assert!(error.message().contains("wasm-bindgen failed"), "{error}");
    assert!(error.message().contains("bindgen exploded"), "{error}");
    assert!(!dir.path().join("dist").exists());
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("staging") || name.contains("backup"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
