# Sundae

Sundae is an Elm-style routing and state layer for [iced](https://github.com/iced-rs/iced):
typed pages and layouts, an explicit route tree, app-owned shared state, history drivers, and
self-contained native/web bundle targets.

Sundae is in early implementation. The design lives in [`design/`](design/README.md); implementation
follows the [roadmap](design/roadmap.md).

## Workspace

| Crate | Role |
|---|---|
| [`sundae`](crates/sundae) | Public facade: runtime/router types, `routes!` and `asset!` macros, `View`/`Element` aliases, the `widget` re-export, and `sundae::image` for logical assets |
| [`sundae-core`](crates/sundae-core) | Logical runtime: route-tree model, layout/page instances and transitions, commands and turn ordering, history `Driver` boundary, extractors/guards, and the metadata-only `Asset` descriptor with `AssetStrategy`/`Assets` |
| [`sundae-macros`](crates/sundae-macros) | Procedural macros: `routes!` validation and generated app runtime glue; `asset!` descriptor expansion with compile-time metadata |
| [`sundae-routing`](crates/sundae-routing) | Restricted path grammar, normalization, `PathTail`, reverse routing, and the matchit-backed router |
| [`sundae-target`](crates/sundae-target) | Target contract only: `Target::bundle`, `BundleRequest`, `BundleArtifacts`, `Logger`, profiles, and compile-target validation |
| [`sundae-vanilla-target`](crates/sundae-vanilla-target) | Native target: `NativeDriver`, iced window hosting (`run_app(WindowConfig)`), cwd asset strategy, and `bundle()` (executable + `assets/` output folder) |
| [`sundae-web-target`](crates/sundae-web-target) | Web target: `WebDriver`/browser history, wasm iced hosting, URL asset strategy, and `WebBuild` (wasm + wasm-bindgen staging + static bundle folder with `assets/`) |
| [`sundae-cli`](crates/sundae-cli) | Target-agnostic bundle tool: library (`TargetRegistry::register`, `execute`, `run_and_print`) and thin `sundae` binary registering the built-in targets |

Rules enforced by [`scripts/check-deps.sh`](scripts/check-deps.sh):

- `sundae-core` never depends on targets, the CLI, macros, or renderers.
- Targets are self-contained: they depend on the contract and core, never on the CLI, the facade, or
  each other.
- Every generic `sundae-cli` library module is target-free; only `src/main.rs` registers the built-in
  targets. The CLI is a tool, not a runner: it has no dev server, watcher, reload, or session loop.
- Targets are configured with typed Rust builders (`WindowConfig`, `WebBuild`), never a config file.

## Assets

`asset!("/assets/logo.png")` produces a compile-time descriptor (source path, origin, media type,
SHA-256 hash, image dimensions) with no embedded bytes. Pages request the `Assets` extractor and call
`sundae::image(&assets, &LOGO)`:

- native resolves `assets/logo.png` relative to the working directory and loads it from disk;
- web resolves `/assets/logo.png` under the serving root and fetches it into an in-memory image
  handle.

`sundae bundle` copies the app's `assets/` directory into the output folder beside the executable
(native) or `index.html` (web), so running or serving from the bundle folder works unchanged.

## Example

- [`examples/field-notes`](examples/field-notes) — standalone native + web app with shared domain
  state, layout navigation, typed path capture, owner-scoped commands, and a logical logo asset.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Native app (run from the example directory so cwd assets resolve)
cd examples/field-notes && cargo run
# Headless route check
cargo run --manifest-path examples/field-notes/Cargo.toml -- --headless /notes/2

# Bundles (output folders contain the app + assets/)
cargo run -p sundae-cli --bin sundae -- bundle --target vanilla \
  --manifest-path examples/field-notes/Cargo.toml
cargo run -p sundae-cli --bin sundae -- bundle --target web \
  --manifest-path examples/field-notes/Cargo.toml
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
