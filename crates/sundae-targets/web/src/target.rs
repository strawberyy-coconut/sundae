use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use sundae_core::AssetStrategy;
use sundae_target::{
    Artifacts, AssetManifest, BuildCtx, BuildRequest, Capability, CargoCommand,
    CompileTargetRequirement, DevCtx, DevSession, Profile, Target, TargetError, TargetOptions,
};

use crate::dev_server::DevServer;

static STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

const WASM_TARGET: &str = "wasm32-unknown-unknown";

/// The web delivery target.
///
/// It compiles the application for `wasm32-unknown-unknown`, assembles a
/// self-contained static distribution directory (hosting document, bootstrap
/// script, wasm module, and assets), and serves it from a localhost development
/// server with a reload-generation endpoint.
#[derive(Clone, Debug)]
pub struct WebTarget {
    wasm_bindgen_program: Option<PathBuf>,
}

impl WebTarget {
    /// Create a web target.
    pub fn new() -> Self {
        Self {
            wasm_bindgen_program: None,
        }
    }

    /// Override the `wasm-bindgen` executable used to generate browser JS glue.
    ///
    /// When neither this override nor the `WASM_BINDGEN` environment variable
    /// is set, the target looks for `wasm-bindgen` on `PATH` and falls back to
    /// raw wasm staging when the command is unavailable.
    pub fn with_wasm_bindgen_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.wasm_bindgen_program = Some(program.into());
        self
    }

    fn wasm_bindgen_program(&self) -> PathBuf {
        self.wasm_bindgen_program
            .clone()
            .or_else(|| std::env::var_os("WASM_BINDGEN").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("wasm-bindgen"))
    }
}

impl Default for WebTarget {
    fn default() -> Self {
        Self::new()
    }
}

impl Target for WebTarget {
    fn name(&self) -> &'static str {
        "web"
    }

    fn asset_strategy(&self, _profile: Profile) -> AssetStrategy {
        // Release builds copy content-addressed assets and emit a manifest.
        // The dev server also serves unhashed project assets from the source root.
        AssetStrategy::HashedUrl {
            base: "/assets".to_owned(),
        }
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Exact(WASM_TARGET)
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[
            Capability::HashedUrlAssets,
            Capability::Clipboard,
            Capability::Storage,
            Capability::Http,
        ]
    }

    fn validate_request(
        &self,
        request: &BuildRequest,
        options: &TargetOptions,
    ) -> Result<(), TargetError> {
        if !request.manifest_path.is_file() {
            return Err(TargetError::new(format!(
                "could not find package manifest `{}`",
                request.manifest_path.display()
            ))
            .with_help("run the web target from an application package or workspace"));
        }
        parse_config(options)?;
        Ok(())
    }

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError> {
        let config = parse_config(ctx.options)?;
        ctx.info("building web target");
        let hooks = ctx.run_hooks()?;
        let hook_names = hooks.executed().join(",");
        let asset_manifest = ctx.build_asset_manifest()?;
        let manifest_path = asset_manifest
            .as_ref()
            .map(|build| build.manifest_path.clone());
        let manifest = asset_manifest.map(|build| build.manifest);

        let cargo = ctx.cargo("build").target(WASM_TARGET);
        let program = self.wasm_bindgen_program();
        let built = build_site(
            ctx.request,
            &config,
            cargo,
            manifest.clone(),
            manifest_path,
            &program,
            |assets, directory| ctx.copy_manifest_assets_to(assets, directory),
        )?;
        match built.wasm_bindgen {
            WasmBindgenOutcome::Generated => {
                ctx.info("generated wasm-bindgen browser JS glue");
            }
            WasmBindgenOutcome::Missing => {
                ctx.warn("wasm-bindgen CLI not found; emitted raw wasm fallback without JS glue");
            }
            WasmBindgenOutcome::NotApplicable => {
                ctx.warn("wasm module has no wasm-bindgen ABI; emitted raw wasm fallback without JS glue");
            }
        }

        let mut artifacts = Artifacts::new(self.name(), ctx.request.profile)
            .with_served_directory(&ctx.request.output_dir)
            .with_metadata("package", built.plan.package.as_str())
            .with_metadata("binary", built.plan.binary.as_str())
            .with_metadata("wasm", built.wasm_name.as_str())
            .with_metadata(
                "wasm_bindgen",
                if matches!(built.wasm_bindgen, WasmBindgenOutcome::Generated) {
                    "true"
                } else {
                    "false"
                },
            )
            .with_metadata("title", built.title.as_str())
            .with_metadata("public_path", built.public_path.as_str())
            .with_metadata("hooks", hook_names);
        for output in &built.outputs {
            artifacts = artifacts.with_output(output);
        }
        if let Some(manifest) = manifest {
            artifacts = artifacts.with_assets(manifest);
        }
        if let Some(path) = &built.manifest_path {
            artifacts = artifacts.with_metadata("asset_manifest", path.display().to_string());
        }
        Ok(artifacts)
    }

    fn dev(&self, ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError> {
        let config = parse_config(ctx.options)?;
        ctx.info("building web target for development");
        ctx.run_hooks()?;
        let asset_manifest = ctx.build_asset_manifest()?;
        let manifest_path = asset_manifest
            .as_ref()
            .map(|build| build.manifest_path.clone());
        let manifest = asset_manifest.map(|build| build.manifest);
        let cargo = ctx.cargo("build").target(WASM_TARGET);
        let program = self.wasm_bindgen_program();
        let built = build_site(
            ctx.request,
            &config,
            cargo,
            manifest,
            manifest_path,
            &program,
            |assets, directory| ctx.copy_manifest_assets_to(assets, directory),
        )?;
        match built.wasm_bindgen {
            WasmBindgenOutcome::Generated => {
                ctx.info("generated wasm-bindgen browser JS glue");
            }
            WasmBindgenOutcome::Missing => {
                ctx.warn("wasm-bindgen CLI not found; emitted raw wasm fallback without JS glue");
            }
            WasmBindgenOutcome::NotApplicable => {
                ctx.warn("wasm module has no wasm-bindgen ABI; emitted raw wasm fallback without JS glue");
            }
        }

        let host = config.host;
        let port = config.dev_port as u16;
        let server = DevServer::start(
            &ctx.request.output_dir,
            Some(ctx.request.app_root.clone()),
            &host,
            port,
            ctx.reload.clone(),
        )?;
        let url = server.url();
        Ok(DevSession::new()
            .with_url(url)
            .with_cleanup(move || server.stop()))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct WebConfig {
    dev_port: u32,
    host: String,
    public_path: String,
    title: String,
    package: Option<String>,
    binary: Option<String>,
    features: Vec<String>,
    no_default_features: bool,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            dev_port: 8080,
            host: "127.0.0.1".to_owned(),
            public_path: "/".to_owned(),
            title: "Sundae".to_owned(),
            package: None,
            binary: None,
            features: Vec::new(),
            no_default_features: false,
        }
    }
}

fn parse_config(options: &TargetOptions) -> Result<WebConfig, TargetError> {
    let config: WebConfig = options.deserialize()?;
    if !(1..=65_535).contains(&config.dev_port) {
        return Err(TargetError::new(format!(
            "invalid [target.web] configuration: `dev_port` must be between 1 and 65535, found {}",
            config.dev_port
        )));
    }
    Ok(config)
}

#[derive(Clone, Debug)]
struct WebBuildPlan {
    package: String,
    binary: String,
    features: Vec<String>,
    no_default_features: bool,
    build_dir: PathBuf,
}

impl WebBuildPlan {
    fn wasm_path(&self, profile: Profile) -> PathBuf {
        self.build_dir
            .join(WASM_TARGET)
            .join(profile.as_str())
            .join(format!("{}.wasm", self.binary))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WasmBindgenOutcome {
    Generated,
    Missing,
    NotApplicable,
}

struct BuiltSite {
    plan: WebBuildPlan,
    wasm_name: String,
    wasm_bindgen: WasmBindgenOutcome,
    title: String,
    public_path: String,
    outputs: Vec<PathBuf>,
    manifest_path: Option<PathBuf>,
}

fn prepare_plan(request: &BuildRequest, config: &WebConfig) -> Result<WebBuildPlan, TargetError> {
    let source = fs::read_to_string(&request.manifest_path).map_err(|error| {
        TargetError::new(format!(
            "could not read package manifest `{}`: {error}",
            request.manifest_path.display()
        ))
    })?;
    let manifest: toml::Value = toml::from_str(&source).map_err(|error| {
        TargetError::new(format!(
            "could not parse package manifest `{}`: {error}",
            request.manifest_path.display()
        ))
    })?;
    let manifest_package = manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str);
    let package = config
        .package
        .clone()
        .or_else(|| manifest_package.map(str::to_owned))
        .ok_or_else(|| {
            TargetError::new(format!(
                "could not determine a package name from `{}`",
                request.manifest_path.display()
            ))
            .with_help("set `package` under [target.web] for workspace manifests")
        })?;
    let binary = config.binary.clone().unwrap_or_else(|| package.clone());
    let features = config.features.clone();
    let no_default_features = config.no_default_features;
    Ok(WebBuildPlan {
        package,
        binary,
        features,
        no_default_features,
        build_dir: request
            .app_root
            .join("target")
            .join("sundae-web-target-build"),
    })
}

fn configure_cargo(command: CargoCommand, plan: &WebBuildPlan) -> CargoCommand {
    let mut command = command
        .arg("--target-dir")
        .arg(plan.build_dir.display().to_string())
        .package(plan.package.clone());
    if !plan.features.is_empty() {
        command = command.features(plan.features.clone());
    }
    if plan.no_default_features {
        command = command.no_default_features();
    }
    command
}

fn build_site<F>(
    request: &BuildRequest,
    config: &WebConfig,
    cargo: CargoCommand,
    manifest: Option<AssetManifest>,
    manifest_path: Option<PathBuf>,
    wasm_bindgen_program: &Path,
    copy_assets: F,
) -> Result<BuiltSite, TargetError>
where
    F: FnOnce(&AssetManifest, &Path) -> Result<Vec<PathBuf>, TargetError>,
{
    let plan = prepare_plan(request, config)?;
    let mut cargo = configure_cargo(cargo, &plan);
    if let Some(path) = &manifest_path {
        cargo = cargo.env("SUNDAE_ASSET_MANIFEST", path.display().to_string());
    }
    let status = cargo.to_command().status().map_err(|error| {
        TargetError::new(format!(
            "could not run cargo build for target `web`: {error}"
        ))
        .with_help("ensure Cargo is installed and the wasm32-unknown-unknown target is available")
    })?;
    if !status.success() {
        return Err(TargetError::new(format!(
            "cargo build for target `web` failed with status {status}"
        )));
    }
    let wasm_source = plan.wasm_path(request.profile);
    if !wasm_source.is_file() {
        return Err(TargetError::new(format!(
            "cargo build succeeded but expected wasm module `{}` was not produced",
            wasm_source.display()
        ))
        .with_help("check the `package`, `binary`, and `features` options under [target.web]"));
    }

    let output_dir = &request.output_dir;
    let title = config.title.clone();
    let public_path = config.public_path.clone();
    let wasm_name = format!("{}.wasm", plan.binary);

    let staging = staging_path(output_dir);
    let mut guard = StagingGuard::new(staging.clone());
    fs::create_dir_all(&staging).map_err(|error| {
        TargetError::new(format!(
            "could not create web staging directory `{}`: {error}",
            staging.display()
        ))
    })?;

    let (wasm_bindgen, bindgen_outputs) =
        run_wasm_bindgen(wasm_bindgen_program, &wasm_source, &staging, &plan.binary)?;
    let wasm_output = staging.join(&wasm_name);
    fs::copy(&wasm_source, &wasm_output).map_err(|error| {
        TargetError::new(format!(
            "could not copy wasm module to `{}`: {error}",
            wasm_output.display()
        ))
    })?;
    let index_path = staging.join("index.html");
    fs::write(&index_path, hosting_document(&title, &public_path)).map_err(|error| {
        TargetError::new(format!(
            "could not write `{}`: {error}",
            index_path.display()
        ))
    })?;
    let bootstrap_path = staging.join("bootstrap.js");
    fs::write(&bootstrap_path, bootstrap_script(&wasm_name)).map_err(|error| {
        TargetError::new(format!(
            "could not write `{}`: {error}",
            bootstrap_path.display()
        ))
    })?;

    let mut outputs = vec![
        staging.join("index.html"),
        staging.join("bootstrap.js"),
        wasm_output,
    ];
    outputs.extend(bindgen_outputs);
    let mut manifest_path = None;
    if let Some(manifest) = manifest {
        let assets_dir = staging.join("assets");
        let mut copied = copy_assets(&manifest, &assets_dir)?;
        outputs.append(&mut copied);
        let path = staging.join("assets-manifest.json");
        manifest
            .write_to(&path)
            .map_err(|error| TargetError::new(error.to_string()))?;
        outputs.push(path.clone());
        manifest_path = Some(path);
    }

    replace_directory(&staging, output_dir)?;
    guard.disarm();

    let outputs = outputs
        .into_iter()
        .map(|path| {
            path.strip_prefix(&staging)
                .map(|relative| output_dir.join(relative))
                .unwrap_or(path)
        })
        .collect();

    Ok(BuiltSite {
        plan,
        wasm_name,
        wasm_bindgen,
        title,
        public_path,
        outputs,
        manifest_path: manifest_path.map(|path| {
            path.strip_prefix(&staging)
                .map(|relative| output_dir.join(relative))
                .unwrap_or(path)
        }),
    })
}

fn run_wasm_bindgen(
    program: &Path,
    wasm_source: &Path,
    staging: &Path,
    out_name: &str,
) -> Result<(WasmBindgenOutcome, Vec<PathBuf>), TargetError> {
    let output = match std::process::Command::new(program)
        .arg("--target")
        .arg("web")
        .arg("--out-dir")
        .arg(staging)
        .arg("--out-name")
        .arg(out_name)
        .arg("--no-typescript")
        .arg(wasm_source)
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((WasmBindgenOutcome::Missing, Vec::new()));
        }
        Err(error) => {
            return Err(TargetError::new(format!(
                "could not run wasm-bindgen `{}`: {error}",
                program.display()
            ))
            .with_help("install wasm-bindgen-cli or set WASM_BINDGEN to its executable path"));
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("failed to find intrinsics") {
            return Ok((WasmBindgenOutcome::NotApplicable, Vec::new()));
        }
        let tail: Vec<&str> = stderr.lines().rev().take(12).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(TargetError::new(format!(
            "wasm-bindgen failed with status {}: {}",
            output.status,
            tail.join(" | ")
        )));
    }
    let js_path = staging.join(format!("{out_name}.js"));
    if !js_path.is_file() {
        return Err(TargetError::new(format!(
            "wasm-bindgen succeeded but did not produce `{}`",
            js_path.display()
        )));
    }
    let bg_wasm_path = staging.join(format!("{out_name}_bg.wasm"));
    let mut outputs = vec![js_path];
    if bg_wasm_path.is_file() {
        outputs.push(bg_wasm_path);
    }
    Ok((WasmBindgenOutcome::Generated, outputs))
}

fn staging_path(output_dir: &Path) -> PathBuf {
    let id = STAGING_COUNTER.fetch_add(1, Ordering::SeqCst);
    let name = output_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("dist");
    let parent = output_dir.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{name}.staging-{}-{id}", std::process::id()))
}

fn replace_directory(staging: &Path, output_dir: &Path) -> Result<(), TargetError> {
    if let Some(parent) = output_dir.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            TargetError::new(format!(
                "could not create output parent `{}`: {error}",
                parent.display()
            ))
        })?;
    }
    let backup = output_dir.with_extension(format!(
        "backup-{}-{}",
        std::process::id(),
        STAGING_COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let had_existing = output_dir.exists();
    if had_existing {
        fs::rename(output_dir, &backup).map_err(|error| {
            TargetError::new(format!(
                "could not stage previous output `{}`: {error}",
                output_dir.display()
            ))
        })?;
    }
    if let Err(error) = fs::rename(staging, output_dir) {
        if had_existing {
            let _ = fs::rename(&backup, output_dir);
        }
        return Err(TargetError::new(format!(
            "could not publish output directory `{}`: {error}",
            output_dir.display()
        )));
    }
    if had_existing {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}

struct StagingGuard {
    path: PathBuf,
    active: bool,
}

impl StagingGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn hosting_document(title: &str, public_path: &str) -> String {
    let title = escape_html(title);
    let public_path = if public_path.trim().is_empty() {
        "/"
    } else {
        public_path.trim()
    };
    let public_path = public_path.trim_start_matches('/').trim_end_matches('/');
    let base = if public_path.is_empty() {
        "/".to_owned()
    } else {
        format!("/{public_path}/")
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
html, body {{ margin: 0; width: 100%; height: 100%; overflow: hidden; background: #111; }}
#sundae-canvas {{ display: block; width: 100%; height: 100%; outline: none; }}
</style>
</head>
<body>
<canvas id="sundae-canvas" tabindex="0"></canvas>
<script type="module" src="{base}bootstrap.js"></script>
</body>
</html>
"#
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn bootstrap_script(wasm_name: &str) -> String {
    let module_name = wasm_name.strip_suffix(".wasm").unwrap_or(wasm_name);
    format!(
        r#"const wasmUrl = new URL("./{wasm_name}", import.meta.url);
const bindgenUrl = new URL("./{module_name}.js", import.meta.url).href;
const canvas = document.getElementById("sundae-canvas");
let lastReload = null;

async function startBindgenIfPresent() {{
  try {{
    const bindgen = await import(bindgenUrl).catch(() => null);
    if (!bindgen || typeof bindgen.default !== "function") return false;
    const exports = await bindgen.default();
    // wasm-bindgen automatically runs `#[wasm_bindgen(start)]` functions during initialization.
    if (typeof bindgen.main === "function") bindgen.main();
    else if (exports && typeof exports.main === "function") exports.main();
    else if (exports && typeof exports._start === "function") exports._start();
    else if (exports && typeof exports.default === "function") exports.default(canvas);
    return true;
  }} catch (error) {{
    console.warn("wasm-bindgen initialization failed; falling back to raw wasm", error);
    return false;
  }}
}}

async function startRawWasm() {{
  const response = await fetch(wasmUrl);
  if (!response.ok) throw new Error(`wasm request failed: ${{response.status}}`);
  const {{ instance }} = await WebAssembly.instantiateStreaming(response, {{}});
  const exports = instance.exports;
  if (typeof exports.main === "function") exports.main();
  else if (typeof exports._start === "function") exports._start();
  else if (typeof exports.default === "function") exports.default(canvas);
}}

async function boot() {{
  try {{
    if (await startBindgenIfPresent()) return;
    await startRawWasm();
  }} catch (error) {{
    document.body.textContent = `Sundae failed to start: ${{error}}`;
    console.error(error);
  }}
}}

async function pollReload() {{
  try {{
    const response = await fetch("/__sundae/reload", {{ cache: "no-store" }});
    if (!response.ok) return;
    const generation = await response.text();
    if (lastReload === null) lastReload = generation;
    else if (generation !== lastReload) location.reload();
  }} catch {{}}
}}

boot();
setInterval(pollReload, 750);
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosting_document_escapes_title_and_references_bootstrap() {
        let html = hosting_document("A <B> & \"C\"", "/");
        assert!(html.contains("<title>A &lt;B&gt; &amp; &quot;C&quot;</title>"));
        assert!(html.contains("id=\"sundae-canvas\""));
        assert!(html.contains("src=\"/bootstrap.js\""));
        let html = hosting_document("Docs", "/app/");
        assert!(html.contains("src=\"/app/bootstrap.js\""));
        let html = hosting_document("Docs", "app");
        assert!(html.contains("src=\"/app/bootstrap.js\""));
    }

    #[test]
    fn bootstrap_script_references_wasm_and_reload_endpoint() {
        let script = bootstrap_script("app.wasm");
        assert!(script.contains("new URL(\"./app.wasm\", import.meta.url)"));
        assert!(script.contains("new URL(\"./app.js\", import.meta.url)"));
        assert!(script.contains("wasm-bindgen initialization"));
        assert!(script.contains("bindgen.default()"));
        assert!(script.contains("\"/__sundae/reload\""));
        assert!(script.contains("WebAssembly.instantiateStreaming"));
    }
}
