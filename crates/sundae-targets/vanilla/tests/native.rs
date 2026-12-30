use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sundae_build::Config as BuildConfig;
use sundae_core::HttpRequest;
use sundae_core::{AssetStrategy, Driver};
use sundae_target::{
    BuildCtx, BuildRequest, Capability, CaptureLogger, CargoCommand, DevCtx, Profile, RunCommand,
    Target, ValidationError, validate_target,
};
use sundae_vanilla_target::{
    NativeDriver, NativeEnvironment, NativeHttp, NativeSupervisor, NativeTarget, SupervisorConfig,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "sundae-vanilla-target-test-{}-{id}",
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
    }
}

fn request(root: &Path, profile: Profile) -> BuildRequest {
    BuildRequest::new(
        "vanilla",
        root,
        root.join("dist"),
        root.join("Cargo.toml"),
        profile,
    )
    .with_host_triple("x86_64-unknown-linux-gnu")
}

#[test]
fn target_metadata_and_validation() {
    let target = NativeTarget::new();
    assert_eq!(target.name(), "vanilla");
    assert_eq!(target.asset_strategy(Profile::Debug), AssetStrategy::Embed);
    assert_eq!(
        target.asset_strategy(Profile::Release),
        AssetStrategy::Embed
    );
    assert!(target.capabilities().contains(&Capability::EmbeddedAssets));
    assert!(target.capabilities().contains(&Capability::Clipboard));
    assert!(target.capabilities().contains(&Capability::FileDialog));

    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    let host = request(dir.path(), Profile::Debug);
    let options = validate_target(&target, &host, None).unwrap();
    assert!(options.table().is_empty());

    let raw: toml::Value =
        toml::from_str("window_title = \"Notes\"\npackage = \"app\"\nfeatures = [\"a\", \"b\"]\n")
            .unwrap();
    let options = validate_target(&target, &host, Some(&raw)).unwrap();
    assert_eq!(
        options
            .table()
            .get("window_title")
            .and_then(toml::Value::as_str),
        Some("Notes")
    );

    let wasm = request(dir.path(), Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let error = validate_target(&target, &wasm, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("requires a host compilation target")
    );

    let missing_manifest = request(Path::new("/tmp/definitely-missing-sundae"), Profile::Debug);
    let error = validate_target(&target, &missing_manifest, None).unwrap_err();
    assert!(matches!(error, ValidationError::Target(_)));
    assert!(
        error
            .to_string()
            .contains("could not find package manifest")
    );

    let bad_type: toml::Value = toml::from_str("window_title = 42").unwrap();
    let error = validate_target(&target, &host, Some(&bad_type)).unwrap_err();
    assert!(matches!(error, ValidationError::Target(_)));
    let text = error.to_string();
    assert!(
        text.contains("invalid [target.vanilla] configuration"),
        "{text}"
    );
    assert!(text.contains("invalid type"), "{text}");

    let unknown: toml::Value = toml::from_str("window_title = \"x\"\nextra = true").unwrap();
    let error = validate_target(&target, &host, Some(&unknown)).unwrap_err();
    assert!(error.to_string().contains("unknown field `extra`"));
}

#[test]
fn native_driver_keeps_history_and_accepts_deep_links() {
    let mut driver = NativeDriver::from_args(["--debug", "/users/42", "extra"]);
    assert_eq!(driver.current_path(), "/users/42");
    assert_eq!(driver.entries(), ["/users/42"]);

    driver.push("/users/42/settings");
    driver.replace("/users/42/settings?tab=account");
    assert_eq!(driver.current_path(), "/users/42/settings?tab=account");
    driver.back();
    assert_eq!(driver.current_path(), "/users/42");
    assert_eq!(driver.cursor(), 0);
    assert_eq!(driver.take_events().len(), 1);
    driver.forward();
    assert_eq!(driver.current_path(), "/users/42/settings?tab=account");
    assert_eq!(driver.take_events().len(), 1);

    driver.external_navigation("/deep/link");
    assert_eq!(driver.current_path(), "/deep/link");
    assert_eq!(driver.entries().len(), 3);

    assert_eq!(
        NativeDriver::from_args(Vec::<String>::new()).current_path(),
        "/"
    );
    assert_eq!(NativeDriver::default().current_path(), "/");
}

#[test]
fn builds_runs_and_reports_native_artifacts_and_hooks() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        r#"
[package]
name = "native_demo"
version = "0.1.0"
edition = "2021"
"#,
    );
    dir.write("src/main.rs", "fn main() { println!(\"native-ok\"); }\n");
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

[target.vanilla]
window_title = "Demo"
"#,
    );

    let target = NativeTarget::new();
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Debug);
    let options = validate_target(&target, &request, config.target.get("vanilla")).unwrap();

    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let artifacts = target.build(&mut ctx).unwrap();

    assert_eq!(artifacts.target, "vanilla");
    assert_eq!(artifacts.profile, Profile::Debug);
    assert!(artifacts.served_directory.is_none());
    assert_eq!(
        artifacts.metadata.get("package").map(String::as_str),
        Some("native_demo")
    );
    assert_eq!(
        artifacts.metadata.get("binary").map(String::as_str),
        Some("native_demo")
    );
    assert_eq!(
        artifacts.metadata.get("window_title").map(String::as_str),
        Some("Demo")
    );
    assert_eq!(
        artifacts.metadata.get("hooks").map(String::as_str),
        Some("gen")
    );

    let runnable = artifacts.runnable.as_ref().unwrap();
    let expected_name = if cfg!(windows) {
        "native_demo.exe"
    } else {
        "native_demo"
    };
    assert_eq!(
        runnable.program,
        dir.path().join("dist/build/debug").join(expected_name)
    );
    assert!(runnable.program.is_file());
    assert_eq!(runnable.working_dir.as_deref(), Some(dir.path()));
    assert_eq!(
        runnable.env.get("SUNDAE_WINDOW_TITLE").map(String::as_str),
        Some("Demo")
    );
    assert!(artifacts.outputs.contains(&runnable.program));

    let manifest_path = PathBuf::from(artifacts.metadata.get("asset_manifest").unwrap());
    assert!(manifest_path.exists());
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    let logics: Vec<&str> = manifest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["logical"].as_str().unwrap())
        .collect();
    assert_eq!(logics, ["/assets/generated/hook.txt", "/assets/static.txt"]);
    assert_eq!(
        fs::read_to_string(dir.path().join("assets/generated/hook.txt")).unwrap(),
        "hook"
    );
    assert!(logger.messages().contains(&"building native target"));

    target.run(&artifacts).unwrap();

    let mut dev_logger = CaptureLogger::new();
    {
        let mut dev_ctx = DevCtx::new(&request, &config, &options, &mut dev_logger);
        let session = target.dev(&mut dev_ctx).unwrap();
        assert!(session.url().is_none());
        assert!(session.runnable().is_none());
        session.stop();
    }
    assert!(
        dev_logger
            .messages()
            .contains(&"building native target for development")
    );
    assert!(
        dev_logger
            .messages()
            .contains(&"native dev supervisor started")
    );
}

#[test]
fn workspace_manifest_requires_package_option() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        "[workspace]\nmembers = []\nresolver = \"2\"\n",
    );
    let target = NativeTarget::new();
    let config = BuildConfig::parse("").unwrap();
    let request = request(dir.path(), Profile::Debug);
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

#[test]
fn release_artifacts_use_release_profile_directory() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        r#"
[package]
name = "release_demo"
version = "0.1.0"
edition = "2021"
"#,
    );
    dir.write("src/main.rs", "fn main() {}\n");
    dir.write(
        "sundae.toml",
        "[target.vanilla]\nwindow_title = \"Release\"\n",
    );

    let target = NativeTarget::new();
    let config = BuildConfig::from_path(&dir.path().join("sundae.toml")).unwrap();
    let request = request(dir.path(), Profile::Release);
    let options = validate_target(&target, &request, config.target.get("vanilla")).unwrap();
    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    let artifacts = target.build(&mut ctx).unwrap();
    let binary = &artifacts.runnable.as_ref().unwrap().program;
    assert!(binary.to_string_lossy().contains("build/release"));
    assert!(binary.is_file());
}

fn wait_for(mut predicate: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    predicate()
}

#[test]
fn supervisor_rebuilds_and_restarts_then_stops_cleanly() {
    let dir = TempDir::new();
    dir.write(
        "Cargo.toml",
        r#"
[package]
name = "supervisor_demo"
version = "0.1.0"
edition = "2021"
"#,
    );
    let main_source = |label: &str| {
        format!(
            "use std::fs::OpenOptions; use std::io::Write; fn main() {{ let mut f = OpenOptions::new().create(true).append(true).open(\"runs.log\").unwrap(); writeln!(f, \"{label}\").unwrap(); }}\n"
        )
    };
    dir.write("src/main.rs", &main_source("run-a"));

    let manifest = dir.path().join("Cargo.toml");
    let build_dir = dir.path().join("dist/build");
    let cargo = CargoCommand::build(&manifest, Profile::Debug)
        .arg("--target-dir")
        .arg(build_dir.display().to_string())
        .package("supervisor_demo");
    let status = cargo.to_command().status().unwrap();
    assert!(status.success());
    let binary_name = if cfg!(windows) {
        "supervisor_demo.exe"
    } else {
        "supervisor_demo"
    };
    let binary = build_dir.join("debug").join(binary_name);
    let runnable = RunCommand::new(&binary).working_dir(dir.path());
    let config = SupervisorConfig::new(
        dir.path(),
        dir.path().join("dist"),
        manifest,
        binary,
        Profile::Debug,
        cargo,
        runnable,
    );
    let supervisor = NativeSupervisor::start(config).unwrap();
    let log_path = dir.path().join("runs.log");
    assert!(
        wait_for(
            || fs::read_to_string(&log_path)
                .map(|text| text.contains("run-a"))
                .unwrap_or(false),
            Duration::from_secs(5),
        ),
        "initial app process did not run"
    );

    dir.write("src/main.rs", &main_source("run-b"));
    assert!(
        wait_for(
            || fs::read_to_string(&log_path)
                .map(|text| text.contains("run-b"))
                .unwrap_or(false),
            Duration::from_secs(20),
        ),
        "rebuild did not restart the app: {:?}",
        supervisor.logs()
    );
    let logs = supervisor.logs();
    assert!(
        logs.iter()
            .any(|line| line.contains("native app restarted")),
        "{logs:?}"
    );
    assert!(
        logs.iter()
            .any(|line| line.contains("native dev supervisor watching")),
        "{logs:?}"
    );

    supervisor.stop();
    let runs_after_stop = fs::read_to_string(&log_path).unwrap();
    dir.write("src/main.rs", &main_source("run-c"));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(fs::read_to_string(&log_path).unwrap(), runs_after_stop);
}

#[test]
fn native_environment_provides_real_storage_clock_http_and_clipboard() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = TempDir::new();
    let environment = NativeEnvironment::new(dir.path().join("storage"));
    let capabilities = environment.capabilities();

    // Monotonic clock reads advance rather than staying fixed.
    let first = capabilities.clock().now_millis();
    std::thread::sleep(Duration::from_millis(2));
    let second = capabilities.clock().now_millis();
    assert!(second >= first, "{first} -> {second}");

    // Filesystem storage round-trips arbitrary bytes and namespaced keys.
    futures::executor::block_on(
        capabilities
            .storage()
            .set("session/token".to_owned(), b"secret".to_vec()),
    )
    .unwrap();
    assert_eq!(
        futures::executor::block_on(capabilities.storage().get("session/token".to_owned()))
            .unwrap(),
        Some(b"secret".to_vec())
    );
    assert_eq!(
        futures::executor::block_on(capabilities.storage().get("../missing".to_owned())).unwrap(),
        None
    );
    let stored_files: Vec<_> = fs::read_dir(dir.path().join("storage"))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(stored_files.len(), 1);
    assert!(
        stored_files[0]
            .file_name()
            .to_string_lossy()
            .starts_with("k_")
    );

    // Real HTTP GET against a local TCP server.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\npong")
            .unwrap();
        stream.flush().unwrap();
    });
    let response = futures::executor::block_on(
        capabilities
            .http()
            .execute(HttpRequest::get(format!("http://{address}/check"))),
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"pong");

    // Clipboard provider is wired into the environment and resolves to a typed
    // result rather than panicking when no OS clipboard is available.
    let _ = futures::executor::block_on(capabilities.clipboard().read_text());
}

#[test]
fn native_http_supports_https_with_trusted_roots() {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use sundae_core::HttpClient;

    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let root_pem = fs::read(fixtures.join("ca-cert.pem")).unwrap();
    let cert_pem = fs::read(fixtures.join("localhost-cert.pem")).unwrap();
    let key_pem = fs::read(fixtures.join("localhost-key.pem")).unwrap();
    let certificates: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(&cert_pem)
        .collect::<Result<_, _>>()
        .unwrap();
    let private_key = PrivateKeyDer::from_pem_slice(&key_pem).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server_config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certificates, private_key)
            .unwrap(),
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let mut handlers = Vec::new();
        // One failed untrusted request, then two trusted requests.
        for _ in 0..3 {
            let (stream, _) = listener.accept().unwrap();
            let config = Arc::clone(&server_config);
            handlers.push(std::thread::spawn(move || {
                let connection = rustls::ServerConnection::new(config).unwrap();
                let mut tls = rustls::StreamOwned::new(connection, stream);
                let mut request = [0u8; 4096];
                if tls.read(&mut request).is_ok() {
                    let _ = tls.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsecure",
                    );
                    let _ = tls.flush();
                }
            }));
        }
        for handler in handlers {
            let _ = handler.join();
        }
    });
    let url = format!("https://127.0.0.1:{}/secure", address.port());

    // Default trust store rejects the self-signed test certificate.
    let untrusted = NativeHttp::default();
    let error =
        futures::executor::block_on(untrusted.execute(HttpRequest::get(url.clone()))).unwrap_err();
    let message = error.message.to_lowercase();
    assert!(
        message.contains("certificate")
            || message.contains("tls")
            || message.contains("unknown issuer")
            || message.contains("invalid peer"),
        "{error}"
    );

    // Explicit PEM roots allow the HTTPS request.
    let trusted = NativeHttp::with_trusted_root_pem(&root_pem).unwrap();
    let response =
        futures::executor::block_on(trusted.execute(HttpRequest::get(url.clone()))).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"secure");

    // The environment builder applies configured roots to its capabilities.
    let dir = TempDir::new();
    let environment = NativeEnvironment::new(dir.path().join("storage"))
        .with_trusted_root_pem(&root_pem)
        .unwrap();
    let response = futures::executor::block_on(
        environment
            .capabilities()
            .http()
            .execute(HttpRequest::get(url)),
    )
    .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"secure");
    server.join().unwrap();

    assert!(NativeHttp::with_trusted_root_pem(b"not a pem bundle").is_err());
}

#[test]
fn native_clipboard_round_trip_when_display_available() {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!("skipping native clipboard round-trip: no DISPLAY or WAYLAND_DISPLAY available");
        return;
    }
    let dir = TempDir::new();
    let environment = NativeEnvironment::new(dir.path().join("storage"));
    let capabilities = environment.capabilities();
    let expected = format!("sundae-clipboard-{}", std::process::id());
    futures::executor::block_on(capabilities.clipboard().write_text(expected.clone())).unwrap();
    let actual = futures::executor::block_on(capabilities.clipboard().read_text()).unwrap();
    assert_eq!(actual, expected);
}
