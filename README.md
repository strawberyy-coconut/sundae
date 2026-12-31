# Sundae

Sundae is an Elm-style routing and state library for [iced](https://github.com/iced-rs/iced):
typed pages and layouts, an explicit route tree, app-owned shared state, commands, extractors,
guards, and a history `Driver` boundary.

Delivery is a separate, downstream metaframework: local native and web bundle targets plus a thin
`bundle` CLI. The library never depends on those crates, and the metaframework consumes only the
public `sundae` facade.

Sundae is in early implementation. The design lives in [`design/`](design/README.md).

## Workspace

### Library (`sundae`)

| Crate | Role |
|---|---|
| [`sundae`](crates/sundae) | Public facade: runtime/router types, `routes!`, `View`/`Element` aliases, `HostedApp`, and the `widget` re-export |
| [`sundae-core`](crates/sundae-core) | Logical runtime: route-tree model, layout/page instances and transitions, commands and turn ordering, history `Driver` boundary and `MemoryDriver`, extractors/guards, and the host-facing `HostedApp` contract |
| [`sundae-macros`](crates/sundae-macros) | The `routes!` procedural macro: validation and generated app runtime glue |
| [`sundae-routing`](crates/sundae-routing) | Restricted path grammar, normalization, `PathTail`, reverse routing, and the matchit-backed router |

### Downstream metaframework

| Crate | Role |
|---|---|
| [`sundae-target`](crates/sundae-target) | Target contract only: `Target` (`name`, `compile_target`, `validate`, `bundle`), `BundleRequest`, `BundleArtifacts`, `Logger`, profiles |
| [`sundae-vanilla-target`](crates/sundae-targets/vanilla) | Native host and bundle target: `NativeDriver`, iced window hosting (`run_app(WindowConfig)`), and `bundle()` (executable output folder) |
| [`sundae-web-target`](crates/sundae-targets/web) | Web host and bundle target: `WebDriver`/browser history, wasm iced hosting, and `WebBuild` (wasm + wasm-bindgen staging + static bundle folder) |
| [`sundae-cli`](crates/sundae-cli) | Target-agnostic bundle tool: library (`TargetRegistry::register`, `execute`, `run_and_print`) and thin `sundae` binary registering the built-in targets |

Rules enforced by [`scripts/check-deps.sh`](scripts/check-deps.sh):

- `sundae-core` never depends on targets, the CLI, macros, renderers, or asset/web crates.
- The library facade `sundae` never depends on the metaframework.
- Targets and CLI are downstream: they depend on the `sundae` facade and never directly on
  `sundae-core`, `sundae-macros`, or `sundae-routing`.
- `sundae-target` is a dependency-free contract; the CLI is a tool, not a runner: no dev server,
  watcher, reload, session loop, templates, or config file.
- Targets are configured with typed Rust builders (`WindowConfig`, `WebBuild`, `NativeTarget`),
  never a config file.
- The library owns no asset abstraction; applications own static files and platform I/O.

## Example

- [`examples/field-notes`](examples/field-notes) — one shared app crate consumed unchanged by three
  launchers: `native` (`sundae-vanilla-target`), `web` (`sundae-web-target`), and `iced` (a custom
  iced host with a hand-written history driver and no delivery crate).

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Custom iced launcher (Field Notes; no target or CLI crates)
cargo run --manifest-path examples/field-notes/iced/Cargo.toml

# Native app (Field Notes)
cargo run --manifest-path examples/field-notes/native/Cargo.toml
# Headless route check
cargo run --manifest-path examples/field-notes/native/Cargo.toml -- --headless /notes/2

# Bundles (output folders contain the app artifacts; no assets directory is copied)
cargo run -p sundae-cli --bin sundae -- bundle --target vanilla \
  --manifest-path examples/field-notes/native/Cargo.toml
cargo run -p sundae-cli --bin sundae -- bundle --target web \
  --manifest-path examples/field-notes/web/Cargo.toml
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
