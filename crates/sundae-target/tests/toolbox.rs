use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use sundae_build::Config;
use sundae_core::{Asset, AssetStrategy};
use sundae_target::{
    Artifacts, BuildCtx, BuildRequest, Capability, CaptureLogger, CargoCommand,
    CompileTargetRequirement, DevCtx, DevSession, LogLevel, Logger, Profile, ReloadBus, RunCommand,
    Target, TargetError, TargetOptions, ValidationError, hash_hex, validate_target,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WebOptions {
    #[serde(default = "default_dev_port")]
    dev_port: u32,
    title: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    open_browser: bool,
    #[serde(default)]
    extra: Vec<String>,
}

fn default_dev_port() -> u32 {
    8080
}

fn default_mode() -> String {
    "fast".to_owned()
}

fn parse_web_options(options: &TargetOptions) -> Result<WebOptions, TargetError> {
    options.deserialize()
}

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sundae-target-test-{}-{id}", std::process::id()));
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

struct WebTarget {
    cleanup_count: Arc<AtomicUsize>,
    cleanup_flag: Arc<AtomicBool>,
    last_reload: Arc<Mutex<Option<ReloadBus>>>,
}

impl WebTarget {
    fn new() -> Self {
        Self {
            cleanup_count: Arc::new(AtomicUsize::new(0)),
            cleanup_flag: Arc::new(AtomicBool::new(false)),
            last_reload: Arc::new(Mutex::new(None)),
        }
    }
}

impl Target for WebTarget {
    fn name(&self) -> &'static str {
        "web"
    }

    fn asset_strategy(&self, profile: Profile) -> AssetStrategy {
        match profile {
            Profile::Debug => AssetStrategy::Inline,
            Profile::Release => AssetStrategy::HashedUrl {
                base: "/assets".to_owned(),
            },
        }
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Exact("wasm32-unknown-unknown")
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::HashedUrlAssets, Capability::FileDialog]
    }

    fn validate_request(
        &self,
        request: &BuildRequest,
        options: &TargetOptions,
    ) -> Result<(), TargetError> {
        let config = parse_web_options(options)?;
        if config.dev_port == 1 {
            return Err(TargetError::new("port 1 is reserved for the web build")
                .with_help("choose a port >= 1024"));
        }
        if request
            .output_dir
            .file_name()
            .and_then(|name| name.to_str())
            == Some("forbidden")
        {
            return Err(TargetError::new("output directory name is not allowed"));
        }
        Ok(())
    }

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError> {
        let config = parse_web_options(ctx.options)?;
        ctx.info("building web target");
        let hook_report = ctx.run_hooks()?;
        let hook_names = hook_report.executed().join(",");
        let incremental = ctx.run_hooks_incremental()?;
        let skipped_names = incremental.skipped().join(",");

        let cargo = ctx
            .cargo("build")
            .target("wasm32-unknown-unknown")
            .feature("web")
            .arg("--locked");
        let cargo_args = cargo.args().join(" ");

        let mut assets = ctx.asset_pipeline();
        let entry = assets.emit_bytes("/generated/app.wasm", "application/wasm", b"wasm-bytes")?;
        let manifest = assets.into_manifest();

        fs::create_dir_all(&ctx.request.output_dir).unwrap();
        fs::write(ctx.request.output_dir.join("index.html"), "<html></html>").unwrap();
        fs::write(ctx.request.output_dir.join(&entry.emitted), b"wasm-bytes").unwrap();

        let dev_port = config.dev_port;
        let title = config.title;
        let mode = config.mode;
        let open_browser = config.open_browser;

        Ok(Artifacts::new(self.name(), ctx.request.profile)
            .with_served_directory(&ctx.request.output_dir)
            .with_assets(manifest)
            .with_output(ctx.request.output_dir.join("index.html"))
            .with_metadata("cargo_args", cargo_args)
            .with_metadata("hook_names", hook_names)
            .with_metadata("skipped_hooks", skipped_names)
            .with_metadata("dev_port", dev_port.to_string())
            .with_metadata("title", title)
            .with_metadata("mode", mode)
            .with_metadata("open_browser", open_browser.to_string())
            .with_metadata("asset_hash", entry.hash))
    }

    fn dev(&self, ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError> {
        let config = parse_web_options(ctx.options)?;
        ctx.info("starting web dev session");
        let url = format!("http://127.0.0.1:{}", config.dev_port);
        *self.last_reload.lock().unwrap() = Some(ctx.reload.clone());
        let flag = Arc::clone(&self.cleanup_flag);
        let count = Arc::clone(&self.cleanup_count);
        Ok(DevSession::new()
            .with_url(url)
            .with_runnable(
                RunCommand::new("serve").arg(ctx.request.output_dir.display().to_string()),
            )
            .with_cleanup(move || {
                flag.store(true, Ordering::SeqCst);
                count.fetch_add(1, Ordering::SeqCst);
            }))
    }
}

struct HostTarget;

impl HostTarget {
    fn new() -> Self {
        Self
    }
}

impl Target for HostTarget {
    fn name(&self) -> &'static str {
        "vanilla"
    }

    fn asset_strategy(&self, _profile: Profile) -> AssetStrategy {
        AssetStrategy::Embed
    }

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError> {
        Ok(Artifacts::new(self.name(), ctx.request.profile).with_runnable(RunCommand::new("app")))
    }
}

fn request(root: &Path, target: &str, profile: Profile) -> BuildRequest {
    BuildRequest::new(
        target,
        root,
        root.join("dist"),
        root.join("Cargo.toml"),
        profile,
    )
    .with_host_triple("x86_64-unknown-linux-gnu")
}

fn raw_options(source: &str) -> toml::Value {
    toml::from_str(source).unwrap()
}

#[test]
fn validates_options_defaults_compile_target_and_callbacks() {
    let target = WebTarget::new();
    let root = Path::new("/tmp/app");
    let request = request(root, "web", Profile::Release);
    let raw = raw_options(
        r#"
        dev_port = 9000
        title = "Notes"
        mode = "full"
        extra = ["a", "b"]
        "#,
    );

    let error = validate_target(&target, &request, Some(&raw)).unwrap_err();
    assert!(matches!(error, ValidationError::Target(_)));
    let text = error.to_string();
    assert!(text.starts_with("error[target]: "), "{text}");
    assert!(
        text.contains("target `web` requires the `wasm32-unknown-unknown` compilation target"),
        "{text}"
    );
    assert!(text.contains("found `x86_64-unknown-linux-gnu`"), "{text}");
    assert!(
        text.contains("help: use `sundae build --target web`"),
        "{text}"
    );

    let request = request.with_compile_target("wasm32-unknown-unknown");
    let validated = validate_target(&target, &request, Some(&raw)).unwrap();
    assert_eq!(validated.target(), "web");
    let config: WebOptions = validated.deserialize().unwrap();
    assert_eq!(config.dev_port, 9000);
    assert_eq!(config.title, "Notes");
    assert_eq!(config.mode, "full");
    assert!(!config.open_browser);
    assert_eq!(config.extra, ["a", "b"]);

    let defaults = validate_target(
        &target,
        &request,
        Some(&raw_options("title = \"Defaults\"")),
    )
    .unwrap();
    let config: WebOptions = defaults.deserialize().unwrap();
    assert_eq!(config.dev_port, 8080);
    assert_eq!(config.title, "Defaults");
    assert_eq!(config.mode, "fast");

    let unknown = validate_target(
        &target,
        &request,
        Some(&raw_options("title = \"x\"\nunknown = 1")),
    )
    .unwrap_err();
    assert!(matches!(unknown, ValidationError::Target(_)));
    assert!(unknown.to_string().contains("unknown field `unknown`"));

    let missing =
        validate_target(&target, &request, Some(&raw_options("dev_port = 8081"))).unwrap_err();
    assert!(missing.to_string().contains("missing field `title`"));

    let callback = validate_target(
        &target,
        &request,
        Some(&raw_options("title = \"x\"\ndev_port = 1")),
    )
    .unwrap_err();
    assert!(callback.to_string().contains("port 1 is reserved"));
    assert!(callback.to_string().contains("help: choose a port >= 1024"));

    let wrong_name = validate_target(&HostTarget::new(), &request, None).unwrap_err();
    assert!(
        wrong_name
            .to_string()
            .contains("build request targets `web`")
    );
}

#[test]
fn host_and_wasm_compile_targets_are_checked_both_ways() {
    let host = HostTarget::new();
    let root = Path::new("/tmp/app");
    let ok = validate_target(&host, &request(root, "vanilla", Profile::Debug), None).unwrap();
    assert!(ok.table().is_empty());

    let with_host =
        request(root, "vanilla", Profile::Debug).with_compile_target("x86_64-unknown-linux-gnu");
    validate_target(&host, &with_host, None).unwrap();

    let wasm =
        request(root, "vanilla", Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let error = validate_target(&host, &wasm, None).unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("requires a host compilation target"),
        "{text}"
    );
    assert!(text.contains("found `wasm32-unknown-unknown`"), "{text}");
    assert!(text.contains("x86_64-unknown-linux-gnu"), "{text}");

    let web = WebTarget::new();
    let host_request = request(root, "web", Profile::Debug);
    assert!(validate_target(&web, &host_request, Some(&raw_options("title = \"x\""))).is_err());
    let mut raw = toml::Table::new();
    raw.insert("title".to_owned(), toml::Value::String("x".to_owned()));
    let value = toml::Value::Table(raw);
    assert!(
        validate_target(
            &web,
            &host_request.with_compile_target("wasm32-unknown-unknown"),
            Some(&value)
        )
        .is_ok()
    );
}

#[test]
fn build_context_runs_hooks_cargo_and_asset_pipeline() {
    let dir = TempDir::new();
    dir.write(
        "sundae.toml",
        r#"
[[hooks]]
name = "gen"
watch = ["src/input.txt"]
outputs = ["generated/hook.txt"]
build = ["sh", "-c", "printf hook > generated/hook.txt"]

[target.web]
dev_port = 9100
title = "Notes"
"#,
    );
    dir.write("src/input.txt", "seed");
    dir.write(
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );

    let config = Config::from_path(&dir.path().join("sundae.toml")).unwrap();
    let raw_target = config.target.get("web").unwrap();
    let request =
        request(dir.path(), "web", Profile::Release).with_compile_target("wasm32-unknown-unknown");
    let options = validate_target(&WebTarget::new(), &request, Some(raw_target)).unwrap();

    let mut logger = CaptureLogger::new();
    let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
    ctx.info("ctx ready");
    assert_eq!(ctx.state_dir(), dir.path().join("target/sundae"));

    let artifacts = WebTarget::new().build(&mut ctx).unwrap();
    assert_eq!(artifacts.target, "web");
    assert_eq!(artifacts.profile, Profile::Release);
    assert_eq!(artifacts.served_directory, Some(dir.path().join("dist")));
    let cargo_args = artifacts.metadata.get("cargo_args").unwrap();
    assert!(cargo_args.contains("build"), "{cargo_args}");
    assert!(cargo_args.contains("--release"), "{cargo_args}");
    assert!(
        cargo_args.contains("--target wasm32-unknown-unknown"),
        "{cargo_args}"
    );
    assert!(cargo_args.contains("--features web"), "{cargo_args}");
    assert!(cargo_args.contains("--locked"), "{cargo_args}");
    assert_eq!(
        artifacts.metadata.get("hook_names").map(String::as_str),
        Some("gen")
    );
    assert_eq!(
        artifacts.metadata.get("skipped_hooks").map(String::as_str),
        Some("gen")
    );
    assert_eq!(
        artifacts.metadata.get("dev_port").map(String::as_str),
        Some("9100")
    );
    assert_eq!(
        artifacts.metadata.get("title").map(String::as_str),
        Some("Notes")
    );
    assert_eq!(
        artifacts.metadata.get("mode").map(String::as_str),
        Some("fast")
    );

    let manifest = artifacts.assets.as_ref().unwrap();
    let entry = manifest.find("/generated/app.wasm").unwrap();
    assert_eq!(entry.hash, hash_hex(b"wasm-bytes"));
    assert!(entry.emitted.starts_with("app.") && entry.emitted.ends_with(".wasm"));
    assert!(dir.path().join("dist").join(&entry.emitted).exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("dist/index.html")).unwrap(),
        "<html></html>"
    );
    let generated = fs::read_to_string(dir.path().join("generated/hook.txt")).unwrap();
    assert_eq!(generated, "hook");
    assert!(
        artifacts
            .outputs
            .contains(&dir.path().join("dist/index.html"))
    );

    assert_eq!(logger.records()[0].level, LogLevel::Info);
    assert!(logger.messages().contains(&"building web target"));
    assert!(logger.messages().contains(&"ctx ready"));
}

#[test]
fn dev_session_exposes_url_runnable_reload_bus_and_cleanup() {
    let dir = TempDir::new();
    let config = Config::parse("").unwrap();
    let target = WebTarget::new();
    let request =
        request(dir.path(), "web", Profile::Debug).with_compile_target("wasm32-unknown-unknown");
    let raw = raw_options("title = \"Dev\"\ndev_port = 9200\nmode = \"fast\"\n");
    let options = validate_target(&target, &request, Some(&raw)).unwrap();

    let mut logger = CaptureLogger::new();
    let bus = ReloadBus::new();
    {
        let mut ctx =
            DevCtx::new(&request, &config, &options, &mut logger).with_reload(bus.clone());
        assert!(ctx.state_dir().ends_with("target/sundae"));
        let cargo = ctx.cargo("check");
        assert_eq!(cargo.args()[0], "check");

        let session = target.dev(&mut ctx).unwrap();
        assert_eq!(session.url(), Some("http://127.0.0.1:9200"));
        let runnable = session.runnable().unwrap();
        assert_eq!(runnable.program, PathBuf::from("serve"));
        assert!(!target.cleanup_flag.load(Ordering::SeqCst));
        assert_eq!(
            target
                .last_reload
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .generation(),
            0
        );

        let mut subscription = bus.subscribe();
        assert_eq!(bus.notify(), 1);
        assert_eq!(
            subscription.wait_timeout(Duration::from_millis(10)),
            Some(1)
        );

        session.stop();
        assert!(target.cleanup_flag.load(Ordering::SeqCst));
        assert_eq!(target.cleanup_count.load(Ordering::SeqCst), 1);

        let dropped = target.dev(&mut ctx).unwrap();
        drop(dropped);
        assert_eq!(target.cleanup_count.load(Ordering::SeqCst), 2);
    }
    assert!(logger.messages().contains(&"starting web dev session"));
}

#[test]
fn default_run_executes_runnable_and_reports_missing_or_failed_commands() {
    let target = HostTarget::new();
    let ok = Artifacts::new("vanilla", Profile::Debug)
        .with_runnable(RunCommand::new("sh").arg("-c").arg("exit 0"));
    assert!(target.run(&ok).is_ok());

    let failed = Artifacts::new("vanilla", Profile::Debug)
        .with_runnable(RunCommand::new("sh").arg("-c").arg("exit 3"));
    assert!(target.run(&failed).is_err());

    let missing = Artifacts::new("vanilla", Profile::Debug);
    let error = target.run(&missing).unwrap_err();
    assert!(error.message().contains("produced no local run command"));
}

#[test]
fn toolbox_asset_and_cargo_helpers_are_usable_independently() {
    let dir = TempDir::new();
    let mut pipeline = sundae_target::AssetPipeline::new(dir.path());
    let hash = hash_hex(b"xyz");
    let asset = Asset::new(
        "/assets/logo.bin",
        "application/octet-stream",
        "hash-xyz",
        None,
        b"xyz",
    );
    let entry = pipeline.emit(asset).unwrap();
    assert_eq!(entry.logical, "/assets/logo.bin");
    assert_eq!(entry.emitted, "logo.hash-xyz.bin");
    assert_eq!(hash, hash_hex(b"xyz"));
    assert_eq!(fs::read(dir.path().join(&entry.emitted)).unwrap(), b"xyz");

    let command = CargoCommand::build("Cargo.toml", Profile::Release)
        .target("wasm32-unknown-unknown")
        .no_default_features();
    let args = command.args();
    assert_eq!(args[0], "build");
    assert!(args.contains(&"--release".to_owned()));
    assert!(args.contains(&"--no-default-features".to_owned()));

    let session = DevSession::new().with_url("http://localhost");
    assert_eq!(session.url(), Some("http://localhost"));
    let mut logger = CaptureLogger::new();
    logger.warn("w");
    let records: Vec<_> = logger.records().to_vec();
    assert_eq!(records[0].message, "w");
}
