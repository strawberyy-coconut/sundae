# Sundae

Sundae is a metaframework for [iced](https://github.com/iced-rs/iced): typed pages and layouts, an
explicit route tree, app-owned shared state, logical assets, build hooks, and delivery targets for
native and web.

Sundae is pre-implementation. The design lives in [`design/`](design/README.md); implementation
follows the [roadmap](design/roadmap.md), one tested milestone at a time.

## Workspace

| Crate | Role |
|---|---|
| [`sundae`](crates/sundae) | Public facade and prelude-level re-exports: runtime types, routing types, and `routes!` (including generated `App` runtime, view/outlet glue, subscriptions, full init effects, capability extraction, and Driver integration when `shared`/`domain` configuration is declared) |
| [`sundae-macros`](crates/sundae-macros) | Procedural macros: `routes!` route-table validation/code generation (topology, wrappers, and the headless `App` runtime with shared/domain configuration) and `asset!` logical asset declarations with metadata, hashing, and compile-time diagnostics |
| [`sundae-build`](crates/sundae-build) | `sundae.toml` hook validation, input/output DAG planning, argv/shell execution with process-group cleanup, stamps/manifests, the pre-compile hook + asset manifest stage, and verified asset copying |
| [`sundae-kit`](crates/sundae-kit) | Immutable typed theme tokens (palette, spacing, radii, typography, components) and styled iced widgets (text roles, button, text input, image, container/card, column/row/stack, scrollable) |
| [`sundae-target`](crates/sundae-target) | `Target` contract, opaque `TargetOptions` configuration forwarding, `BuildCtx`/`DevCtx` toolbox (hooks, Cargo builder, asset pipeline, logger, watcher/debounce, reload bus), and `Artifacts`/`DevSession` types |
| [`sundae-vanilla-target`](crates/sundae-targets/vanilla) | Native desktop target: host Cargo build/layout, embedded assets, hook + asset-manifest ordering, runnable artifacts, target-owned configuration deserialization/validation, `NativeDriver`, iced window hosting (`run`/`run_with_subscription`/`run_app`), real native capability providers with rustls HTTPS and trusted-root configuration, cross-platform process-tree cleanup, and `NativeSupervisor` watch/rebuild/restart development loop |
| [`sundae-web-target`](crates/sundae-targets/web) | Web target: wasm32 compilation, asset manifest/copy, atomic static distribution assembly with wasm-bindgen JS glue staging and bootstrap, `WebDriver` browser history boundary with a wasm `BrowserWindowBackend`, iced WebGL canvas hosting (`run`/`run_with_subscription`/`run_app`), real browser capability providers verified in Chromium, and localhost `DevServer` with unhashed asset fallback and reload endpoint |
| [`sundae-cli`](crates/sundae-cli) | The `sundae` command and orchestration library: `new` runnable kit UI starter generation (`vanilla`, `vanilla-web`) over the generated runtime and iced desktop/browser hosts, `build`/`dev` coordination over a target registry with `sundae-target-<name>` discovery, raw target-config forwarding with target-side validation before Cargo, and generated-project integration tests |
| [`sundae-routing`](crates/sundae-routing) | Restricted path grammar, normalization, `PathTail`, reverse routing, matchit probe and runtime router wrapper |
| [`sundae-core`](crates/sundae-core) | Pure route-tree model, route chains and transition planning, instance liveness and stale-delivery rejection, commands and turn ordering, the history `Driver`, capability traits with deterministic fakes, borrowed extractor/handler adapters (`Path`, `Query`, `RouteInfo`, `Scope`), and guard resolution with the bounded redirect loop |

Crates are added to the workspace as milestones need them. `sundae-core` does not depend on a target
crate, and `sundae-routing` stays independent of iced so the route macro and runtime share the same
path rules.

## Examples

- [`examples/field-notes`](examples/field-notes) — standalone native + web app with shared domain state, layout navigation, typed path capture, persistence, and clipboard use.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
./scripts/check-deps.sh

# Optional browser smoke tooling: chromium, chromedriver, wasm-bindgen, python3
python3 scripts/browser-smoke.py --starter-dist dist/web --caps-dist <caps-dist>
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions use the same dual license with a Developer
Certificate of Origin sign-off.
