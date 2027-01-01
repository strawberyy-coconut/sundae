//! Bundle the Guestbook wasm app into the host server binary.
//!
//! The app crate (`app/`) does not depend on this server crate, so building it
//! from this build script is not recursive. The server never links the app as a
//! Rust library; the app's wasm output and static files are staged into
//! `OUT_DIR` and embedded into the server binary as static bytes.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app/Cargo.toml");
    println!("cargo:rerun-if-changed=app/src");
    println!("cargo:rerun-if-changed=app/assets");
    println!("cargo:rerun-if-changed=site");

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let app_manifest = manifest_dir.join("app/Cargo.toml");
    let target_dir = workspace_root.join("target/guestbook-app");
    let profile = std::env::var("PROFILE").expect("PROFILE is set by Cargo");

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut app_build = Command::new(cargo);
    app_build
        .arg("build")
        .arg("--manifest-path")
        .arg(&app_manifest)
        .arg("--target")
        .arg("wasm32-unknown-unknown")
        .arg("--bin")
        .arg("guestbook")
        .env("CARGO_TARGET_DIR", &target_dir);
    if profile == "release" {
        app_build.arg("--release");
    }
    let status = app_build
        .status()
        .expect("failed to run cargo to build the guestbook-app wasm crate");
    if !status.success() {
        panic!("guestbook-app wasm build failed with {status}");
    }

    let wasm = target_dir
        .join("wasm32-unknown-unknown")
        .join(&profile)
        .join("guestbook.wasm");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let dist = out_dir.join("dist");
    if dist.exists() {
        fs::remove_dir_all(&dist).expect("failed to clear staged dist directory");
    }
    fs::create_dir_all(dist.join("assets")).expect("failed to create staged dist directory");

    let wasm_bindgen = std::env::var_os("WASM_BINDGEN").unwrap_or_else(|| "wasm-bindgen".into());
    let status = Command::new(wasm_bindgen)
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&dist)
        .arg("--out-name")
        .arg("guestbook")
        .arg(&wasm)
        .status()
        .expect("failed to run the wasm-bindgen CLI (install wasm-bindgen 0.2.131)");
    if !status.success() {
        panic!("wasm-bindgen failed with {status}");
    }

    for file in ["index.html", "bootstrap.js"] {
        fs::copy(manifest_dir.join("site").join(file), dist.join(file))
            .unwrap_or_else(|error| panic!("failed to stage site/{file}: {error}"));
    }
    for file in ["messages.json", "stamp.png"] {
        fs::copy(
            manifest_dir.join("app/assets").join(file),
            dist.join("assets").join(file),
        )
        .unwrap_or_else(|error| panic!("failed to stage app/assets/{file}: {error}"));
    }

    let mut files = Vec::new();
    collect_files(&dist, &dist, &mut files);
    files.sort();

    let mut generated = String::from("const EMBEDDED: &[EmbeddedFile] = &[\n");
    for (relative, path) in files {
        let content_type = content_type(&path);
        let path = path
            .to_str()
            .expect("staged asset path is valid UTF-8")
            .replace('\\', "/");
        writeln!(
            generated,
            "    EmbeddedFile {{ path: {relative:?}, content_type: {content_type:?}, bytes: include_bytes!({path:?}) }},"
        )
        .expect("writing to a string cannot fail");
    }
    generated.push_str("];\n");
    fs::write(out_dir.join("embedded.rs"), generated)
        .expect("failed to write embedded asset table");
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(directory).expect("failed to read staged dist directory") {
        let entry = entry.expect("failed to read staged dist entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, files);
        } else {
            let relative = path
                .strip_prefix(root)
                .expect("staged file is inside dist")
                .to_str()
                .expect("staged asset path is valid UTF-8")
                .replace('\\', "/");
            files.push((relative, path));
        }
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "png" => "image/png",
        "ttf" => "font/ttf",
        "css" => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    }
}
