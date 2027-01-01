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
| [`sundae-vanilla-driver`](crates/sundae-drivers/vanilla) | Native host: `NativeHistory`, `WindowConfig` (title, fonts, default font), and iced window hosting (`run_app`) |
| [`sundae-web-driver`](crates/sundae-drivers/web) | Browser host: `WebHistory`/browser history backends, `WebConfig` (fonts, default font), and wasm iced hosting (`run_app`) |

Rules enforced by [`scripts/check-deps.sh`](scripts/check-deps.sh):

- `sundae-core` never depends on drivers, macros, renderers, or asset/web crates.
- The library facade `sundae` never depends on driver crates.
- Drivers are downstream: they depend on the `sundae` facade and never directly on
  `sundae-core`, `sundae-macros`, or `sundae-routing`.
- Drivers host applications and provide platform history (and later persistent state storage only).
  They do not compile, bundle, or serve applications, and there is no CLI or config file.
- The library owns no asset abstraction; applications own static files and platform I/O.

## Validation apps

Each validation app focuses on one driver and owns its own assets and build/serve files. Each keeps
a `FINDINGS.md` recording what the exercise revealed.

| Example | Driver | Focus |
|---|---|---|
| [`examples/field-notes`](examples/field-notes) | `sundae-vanilla-driver` (native only) | sidecar asset from disk, app font config, form validation, stale page-task result, `--headless` |
| [`examples/guestbook`](examples/guestbook) | `sundae-web-driver` (web only) | browser history, deep links/reloads, query/fragment navigation, typed guard return-to, fetched/embedded assets, app font config |
| [`examples/ledger`](examples/ledger) | custom driver under `examples/ledger/driver` | full third driver on the public facade: host loop, typed config, file-persisted `History`, page-owned subscription |

Field Notes and Ledger each keep their app model and launcher in one crate (with Ledger's custom
driver as its own crate under `examples/ledger/driver`). Guestbook keeps its app model + wasm
launcher in `guestbook-app` and its host axum server in `guestbook-server`. No validation app
imports `sundae::__private`.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Native validation app (Field Notes)
cargo run -p field-notes
cargo run -p field-notes -- --headless /notes/2

# Web validation app (Guestbook): build.rs builds the wasm app crate and bundles it
cargo run -p guestbook-server

# Custom-driver validation app (Ledger)
cargo run -p ledger
cargo run -p ledger -- --headless /entries/2
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
