# Sundae

Sundae is an Elm-style routing and state library for [iced](https://github.com/iced-rs/iced):
typed pages and layouts, an explicit route tree, app-owned shared state, commands, extractors,
guards, and the history `History` boundary.

Platform **driver** crates provide thin native and web hosts, the platform history implementations,
and (in the future) persistent state storage. They consume only the public `sundae` facade. Sundae
does not bundle applications and ships no CLI; Cargo and ordinary application tooling own builds.

Sundae is in early implementation. The design lives in [`design/`](design/README.md).

## Workspace

### Library (`sundae`)

| Crate | Role |
|---|---|
| [`sundae`](crates/sundae) | Public facade: runtime/router types, `routes!`, `Cmd`, `View`/`Element` aliases, `HostedApp`, `History`, and the `widget` re-export |
| [`sundae-core`](crates/sundae-core) | Logical runtime: route-tree model, root/layout/page state instances and transitions, explicit-effect commands and turn ordering, the history `History` boundary and `MemoryHistory`, extractors/guards, and the host-facing `HostedApp` contract |
| [`sundae-macros`](crates/sundae-macros) | The `routes!` topology macro: validation and hidden generated runtime glue |
| [`sundae-routing`](crates/sundae-routing) | Restricted path grammar, normalization, `PathTail`, reverse routing, and the matchit-backed router |

### Platform drivers

| Crate | Role |
|---|---|
| [`sundae-vanilla-driver`](crates/sundae-drivers/vanilla) | Native host: `NativeHistory`, `WindowConfig`, and iced window hosting (`run_app`) |
| [`sundae-web-driver`](crates/sundae-drivers/web) | Browser host: `WebHistory`/browser history backends and wasm iced hosting (`run_app`) |

Rules enforced by [`scripts/check-deps.sh`](scripts/check-deps.sh):

- `sundae-core` never depends on drivers, macros, renderers, or asset/web crates.
- The library facade `sundae` never depends on driver crates.
- Drivers are downstream: they depend on the `sundae` facade and never directly on
  `sundae-core`, `sundae-macros`, or `sundae-routing`.
- Drivers host applications and provide platform history (and later persistent state storage only).
  They do not compile, bundle, or serve applications, and there is no CLI or config file.
- The library owns no asset abstraction; applications own static files and platform I/O.

## Example

- [`examples/field-notes`](examples/field-notes) — one shared app crate consumed unchanged by three
  launchers: `native` (`sundae-vanilla-driver`), `web` (`sundae-web-driver`), and `iced` (a custom
  iced host with a hand-written `History` implementation and no driver crate).

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Custom iced launcher (Field Notes; no driver crate)
cargo run --manifest-path examples/field-notes/iced/Cargo.toml

# Native app (Field Notes)
cargo run --manifest-path examples/field-notes/native/Cargo.toml
# Headless route check
cargo run --manifest-path examples/field-notes/native/Cargo.toml -- --headless /notes/2
```

The web launcher owns its wasm build and hosting document; see
[`examples/field-notes/web/README.md`](examples/field-notes/web/README.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
