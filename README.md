# Sundae

Sundae is an Elm-style routing and state library for [iced](https://github.com/iced-rs/iced):
typed pages and layouts, an explicit route tree, app-owned shared state, commands, extractors,
guards, and the history `History` boundary.

Delivery is a separate, downstream metaframework: platform **drivers** (native and web) and a thin
`bundle` CLI. The library never depends on those crates, and the metaframework consumes only the
public `sundae` facade.

Sundae is in early implementation. The design lives in [`design/`](design/README.md).

## Workspace

### Library (`sundae`)

| Crate | Role |
|---|---|
| [`sundae`](crates/sundae) | Public facade: runtime/router types, `routes!`, `Cmd`, `View`/`Element` aliases, `HostedApp`, `History`, and the `widget` re-export |
| [`sundae-core`](crates/sundae-core) | Logical runtime: route-tree model, root/layout/page state instances and transitions, explicit-effect commands and turn ordering, the history `History` boundary and `MemoryHistory`, extractors/guards, and the host-facing `HostedApp` contract |
| [`sundae-macros`](crates/sundae-macros) | The `routes!` topology macro: validation and hidden generated runtime glue |
| [`sundae-routing`](crates/sundae-routing) | Restricted path grammar, normalization, `PathTail`, reverse routing, and the matchit-backed router |

### Downstream metaframework

| Crate | Role |
|---|---|
| [`sundae-driver`](crates/sundae-driver) | Driver contract only: `Driver` (`name`, `compile_target`, `validate`, `bundle`), `BundleRequest`, `BundleArtifacts`, `DriverError`, `Logger`, profiles |
| [`sundae-vanilla-driver`](crates/sundae-drivers/vanilla) | Native driver: `NativeHistory`, iced window hosting (`run_app(WindowConfig)`), and `bundle()` (executable output folder) |
| [`sundae-web-driver`](crates/sundae-drivers/web) | Web driver: `WebHistory`/browser history backends, wasm iced hosting, and `WebBuild` (wasm + wasm-bindgen staging + static bundle folder) |
| [`sundae-cli`](crates/sundae-cli) | Driver-agnostic bundle tool: library (`DriverRegistry::register`, `execute`, `run_and_print`) and thin `sundae` binary registering the built-in drivers |

Rules enforced by [`scripts/check-deps.sh`](scripts/check-deps.sh):

- `sundae-core` never depends on drivers, the CLI, macros, renderers, or asset/web crates.
- The library facade `sundae` never depends on the metaframework.
- Drivers and CLI are downstream: they depend on the `sundae` facade and never directly on
  `sundae-core`, `sundae-macros`, or `sundae-routing`.
- `sundae-driver` is a dependency-free contract; the CLI is a tool, not a runner: no dev server,
  watcher, reload, session loop, templates, or config file.
- Drivers are configured with typed Rust builders (`WindowConfig`, `WebBuild`, `VanillaDriver`),
  never a config file.
- The library owns no asset abstraction; applications own static files and platform I/O.

## Example

- [`examples/field-notes`](examples/field-notes) — one shared app crate consumed unchanged by three
  launchers: `native` (`sundae-vanilla-driver`), `web` (`sundae-web-driver`), and `iced` (a custom
  iced host with a hand-written `History` implementation and no delivery crate).

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Custom iced launcher (Field Notes; no driver or CLI crates)
cargo run --manifest-path examples/field-notes/iced/Cargo.toml

# Native app (Field Notes)
cargo run --manifest-path examples/field-notes/native/Cargo.toml
# Headless route check
cargo run --manifest-path examples/field-notes/native/Cargo.toml -- --headless /notes/2

# Bundles (output folders contain the app artifacts; no assets directory is copied)
cargo run -p sundae-cli --bin sundae -- bundle --driver vanilla \
  --manifest-path examples/field-notes/native/Cargo.toml
cargo run -p sundae-cli --bin sundae -- bundle --driver web \
  --manifest-path examples/field-notes/web/Cargo.toml
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
