use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_target::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Logger, Profile, Target, TargetError,
};

static STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);
const WASM_TARGET: &str = "wasm32-unknown-unknown";

/// An error produced while building or bundling the web target.
pub type WebBuildError = TargetError;

/// Builds a self-contained static web bundle for one application.
#[derive(Clone, Debug)]
pub struct WebBuild {
    manifest_path: PathBuf,
    output_dir: PathBuf,
    profile: Profile,
    title: Option<String>,
    public_path: String,
    package: Option<String>,
    binary: Option<String>,
    features: Vec<String>,
    no_default_features: bool,
    wasm_bindgen_program: Option<PathBuf>,
}

impl WebBuild {
    /// Create a builder for the package at `manifest_path`.
    pub fn new(manifest_path: impl Into<PathBuf>) -> Self {
        let manifest_path = manifest_path.into();
        let app_root = manifest_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            manifest_path,
            output_dir: app_root.join("dist").join("web"),
            profile: Profile::Debug,
            title: None,
            public_path: "/".to_owned(),
            package: None,
            binary: None,
            features: Vec::new(),
            no_default_features: false,
            wasm_bindgen_program: None,
        }
    }

    /// Set the output directory (default `dist/web` beside the manifest).
    pub fn output_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.output_dir = directory.into();
        self
    }

    /// Set the build profile.
    pub fn profile(mut self, profile: Profile) -> Self {
        self.profile = profile;
        self
    }

    /// Set the HTML document title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Set the public serving path prefix.
    pub fn public_path(mut self, path: impl Into<String>) -> Self {
        self.public_path = path.into();
        self
    }

    /// Override the Cargo package name.
    pub fn package(mut self, package: impl Into<String>) -> Self {
        self.package = Some(package.into());
        self
    }

    /// Override the wasm binary name.
    pub fn binary(mut self, binary: impl Into<String>) -> Self {
        self.binary = Some(binary.into());
        self
    }

    /// Enable Cargo features.
    pub fn features(mut self, features: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.features = features.into_iter().map(Into::into).collect();
        self
    }

    /// Disable default Cargo features.
    pub fn no_default_features(mut self) -> Self {
        self.no_default_features = true;
        self
    }

    /// Override the `wasm-bindgen` executable.
    pub fn wasm_bindgen_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.wasm_bindgen_program = Some(program.into());
        self
    }

    /// Compile the wasm app and assemble the static bundle folder.
    pub fn bundle(self) -> Result<WebArtifacts, WebBuildError> {
        let plan = prepare_plan(
            &self.manifest_path,
            self.package.as_deref(),
            self.binary.as_deref(),
        )?;
        let title = self
            .title
            .clone()
            .unwrap_or_else(|| plan.package.replace(['-', '_'], " "));
        let build_dir = plan.app_root.join("target").join("sundae-web-target-build");

        let mut cargo = std::process::Command::new("cargo");
        cargo
            .arg("build")
            .arg("--manifest-path")
            .arg(&self.manifest_path)
            .arg("--target")
            .arg(WASM_TARGET)
            .arg("--target-dir")
            .arg(&build_dir)
            .arg("--package")
            .arg(&plan.package);
        if self.profile == Profile::Release {
            cargo.arg("--release");
        }
        if !self.features.is_empty() {
            cargo.arg("--features").arg(self.features.join(","));
        }
        if self.no_default_features {
            cargo.arg("--no-default-features");
        }
        let status = cargo.status().map_err(|error| {
            TargetError::new(format!(
                "could not run cargo build for target `web`: {error}"
            ))
            .with_help("ensure Cargo and the wasm32-unknown-unknown target are installed")
        })?;
        if !status.success() {
            return Err(TargetError::new(format!(
                "cargo build for target `web` failed with status {status}"
            )));
        }

        let wasm_source = plan.wasm_path(&build_dir, self.profile);
        if !wasm_source.is_file() {
            return Err(TargetError::new(format!(
                "cargo build succeeded but expected wasm module `{}` was not produced",
                wasm_source.display()
            ))
            .with_help("check the package and binary names in Cargo.toml"));
        }

        let output_dir = &self.output_dir;
        let staging = staging_path(output_dir);
        let mut guard = StagingGuard::new(staging.clone());
        fs::create_dir_all(&staging).map_err(|error| {
            TargetError::new(format!(
                "could not create web staging directory `{}`: {error}",
                staging.display()
            ))
        })?;

        let program = self
            .wasm_bindgen_program
            .clone()
            .or_else(|| std::env::var_os("WASM_BINDGEN").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("wasm-bindgen"));
        let (wasm_bindgen, mut outputs) =
            run_wasm_bindgen(&program, &wasm_source, &staging, &plan.binary)?;

        let wasm_name = format!("{}.wasm", plan.binary);
        let wasm_output = staging.join(&wasm_name);
        fs::copy(&wasm_source, &wasm_output).map_err(|error| {
            TargetError::new(format!(
                "could not copy wasm module to `{}`: {error}",
                wasm_output.display()
            ))
        })?;
        let index_path = staging.join("index.html");
        fs::write(&index_path, hosting_document(&title, &self.public_path)).map_err(|error| {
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
        outputs.push(index_path);
        outputs.push(bootstrap_path);
        outputs.push(wasm_output);

        let assets_source = plan.app_root.join("assets");
        if assets_source.is_dir() {
            let mut asset_outputs = Vec::new();
            copy_dir(&assets_source, &staging.join("assets"), &mut asset_outputs)?;
            outputs.extend(asset_outputs);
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

        Ok(WebArtifacts {
            output_dir: output_dir.clone(),
            outputs,
            package: plan.package,
            binary: plan.binary,
            wasm_bindgen_generated: matches!(wasm_bindgen, WasmBindgenOutcome::Generated),
            title,
            public_path: self.public_path,
        })
    }
}

/// Result of a successful [`WebBuild::bundle`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebArtifacts {
    /// Bundle output folder.
    pub output_dir: PathBuf,
    /// Produced files inside `output_dir`.
    pub outputs: Vec<PathBuf>,
    /// Cargo package name.
    pub package: String,
    /// Wasm binary name (without extension).
    pub binary: String,
    /// Whether wasm-bindgen generated browser JS glue.
    pub wasm_bindgen_generated: bool,
    /// HTML title used.
    pub title: String,
    /// Public path prefix used.
    pub public_path: String,
}

/// Web bundle target used by the CLI registry.
#[derive(Clone, Debug, Default)]
pub struct WebTarget {
    /// Override the HTML title (defaults to the package name).
    pub title: Option<String>,
    /// Public serving path prefix.
    pub public_path: Option<String>,
    /// Cargo features.
    pub features: Vec<String>,
    /// Disable default features.
    pub no_default_features: bool,
}

impl WebTarget {
    /// Create a web target with defaults.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Target for WebTarget {
    fn name(&self) -> &'static str {
        "web"
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        CompileTargetRequirement::Exact(WASM_TARGET)
    }

    fn validate(&self, request: &BundleRequest) -> Result<(), TargetError> {
        if !request.manifest_path.is_file() {
            return Err(TargetError::new(format!(
                "could not find package manifest `{}`",
                request.manifest_path.display()
            ))
            .with_help("pass --manifest-path <path/to/Cargo.toml>"));
        }
        Ok(())
    }

    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, TargetError> {
        log.info(&format!(
            "building web application for {:?}",
            request.profile
        ));
        let mut build = WebBuild::new(&request.manifest_path)
            .output_dir(&request.output_dir)
            .profile(request.profile)
            .features(self.features.clone());
        if let Some(title) = &self.title {
            build = build.title(title);
        }
        if let Some(public_path) = &self.public_path {
            build = build.public_path(public_path);
        }
        if self.no_default_features {
            build = build.no_default_features();
        }
        let artifacts = build.bundle()?;
        if !artifacts.wasm_bindgen_generated {
            log.warn(
                "wasm-bindgen CLI not found or not applicable; emitted raw wasm fallback without JS glue",
            );
        }
        log.info(&format!(
            "bundled web application at `{}`",
            artifacts.output_dir.display()
        ));
        let mut report = BundleArtifacts::new(self.name(), request.profile, &artifacts.output_dir)
            .with_metadata("package", artifacts.package.clone())
            .with_metadata("binary", artifacts.binary.clone())
            .with_metadata("title", artifacts.title.clone())
            .with_metadata("public_path", artifacts.public_path.clone());
        for output in artifacts.outputs {
            report = report.with_output(output);
        }
        Ok(report)
    }
}

#[derive(Clone, Debug)]
struct WebBuildPlan {
    app_root: PathBuf,
    package: String,
    binary: String,
}

impl WebBuildPlan {
    fn wasm_path(&self, build_dir: &Path, profile: Profile) -> PathBuf {
        build_dir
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

fn prepare_plan(
    manifest_path: &Path,
    package_override: Option<&str>,
    binary_override: Option<&str>,
) -> Result<WebBuildPlan, TargetError> {
    let source = fs::read_to_string(manifest_path).map_err(|error| {
        TargetError::new(format!(
            "could not read package manifest `{}`: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest: toml::Value = toml::from_str(&source).map_err(|error| {
        TargetError::new(format!(
            "could not parse package manifest `{}`: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest_package = manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str);
    let package = package_override
        .map(str::to_owned)
        .or_else(|| manifest_package.map(str::to_owned))
        .ok_or_else(|| {
            TargetError::new(format!(
                "could not determine a package name from `{}`",
                manifest_path.display()
            ))
            .with_help("set WebTarget::package / WebBuild::package for workspace manifests")
        })?;
    let binary = binary_override
        .map(str::to_owned)
        .unwrap_or_else(|| package.clone());
    let app_root = manifest_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(WebBuildPlan {
        app_root,
        package,
        binary,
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

fn copy_dir(source: &Path, target: &Path, outputs: &mut Vec<PathBuf>) -> Result<(), TargetError> {
    fs::create_dir_all(target).map_err(|error| {
        TargetError::new(format!(
            "could not create asset directory `{}`: {error}",
            target.display()
        ))
    })?;
    let entries = fs::read_dir(source).map_err(|error| {
        TargetError::new(format!(
            "could not read asset directory `{}`: {error}",
            source.display()
        ))
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| TargetError::new(error.to_string()))?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &destination, outputs)?;
        } else {
            fs::copy(&path, &destination).map_err(|error| {
                TargetError::new(format!(
                    "could not copy asset `{}` to `{}`: {error}",
                    path.display(),
                    destination.display()
                ))
            })?;
            outputs.push(destination);
        }
    }
    Ok(())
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

async function startBindgenIfPresent() {{
  try {{
    const bindgen = await import(bindgenUrl).catch(() => null);
    if (!bindgen || typeof bindgen.default !== "function") return false;
    const exports = await bindgen.default();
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

boot();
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
    }

    #[test]
    fn bootstrap_script_references_wasm() {
        let script = bootstrap_script("app.wasm");
        assert!(script.contains("new URL(\"./app.wasm\", import.meta.url)"));
        assert!(script.contains("new URL(\"./app.js\", import.meta.url)"));
        assert!(script.contains("wasm-bindgen initialization"));
        assert!(script.contains("WebAssembly.instantiateStreaming"));
    }
}
