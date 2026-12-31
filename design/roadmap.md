# Roadmap

Sundae is now split into a library for iced and a downstream metaframework (D69). Assets are removed
from both layers (D70), and the library's host seam is the asset-free `HostedApp` contract (D71).
This page records what is implemented and the order for the next work; each step should produce
tests the next step depends on.

## Current state

The library is implemented and tested:

- Route tree, `sundae-routing` path rules, matchit validation, reverse routing, and instance chains.
- Commands, navigation intents, turn ordering, ancestor message waves, and stale-result rejection.
- `routes!` topology macro with compile-fail coverage, hidden generated internals, root state scope support, and explicit-effect command aliases.
- Layouts, extractors (`FromRef`, `Scope`, `Path<T>`, `PathTail`, `Query<T>`, `RouteInfo`), guards,
  the root shared-state scope, and owner-scoped commands.
- `History`/`HistoryAction`/`HistoryEvent`/`MemoryHistory`, `HostedApp`, `RuntimeApp`, and iced
  `Task`/`Subscription` plumbing.
- `examples/field-notes/iced`: a custom iced host depending on `field-notes-app`, `sundae`, and
  `iced`, with no delivery crate in its tree.

The downstream metaframework is implemented and tested:

- `sundae-driver`: dependency-free `Driver` contract (`name`, `compile_target`, `validate`,
  `bundle`), `BundleRequest`, `BundleArtifacts`, `Profile`, `Logger`.
- `sundae-vanilla-driver`: `NativeHistory`, iced window hosting, `run_app`/`WindowConfig`, headless
  route check, and executable bundle output.
- `sundae-web-driver`: `WebDriver`, `WebHistory`/browser history backends, wasm iced WebGL hosting, `run_app`, wasm compile,
  wasm-bindgen staging with raw-wasm fallback, and atomic static bundle assembly.
- `sundae-cli`: `DriverRegistry`/`execute`/`run_and_print` library plus thin `sundae` binary with
  `bundle`, `drivers`, help, and version.
- `examples/field-notes` split into `app`, `iced`, `native`, and `web`, with the shared app crate
  depending only on `sundae`.

Removed and not planned to return inside the library: `sundae-kit`, platform capability traits and
providers, the `sundae-build` hook engine, `sundae.toml` and driver config tables, asset macros and
strategies, the dev server/supervisor, and the external driver process protocol (D61–D72).

## 1. Library API audit

- Re-review the public `sundae` surface after the split: anything only the metaframework needed that
  leaked into the facade, hidden `__private` items that downstream examples accidentally rely on,
  and unused re-exports.
- Settle the `HostedApp` name and shape; decide whether a host loop example belongs in rustdoc.
- Add compile-fail coverage for the asset-free extractor set and the simplified `HostedApp::create`
  signature.
- Keep the facade description and rustdoc free of metaframework language: `sundae` is a library for
  iced; drivers are downstream.

## 2. Metaframework ergonomics

- Decide whether a downstream umbrella crate is warranted now that `field-notes` depends on a driver
  crate directly.
- Add a minimal third-party driver fixture (a `Driver` implemented outside the workspace and
  registered through `sundae-cli`'s library API) to prove the contract is usable without the built-in
  drivers.
- Revisit whether `VanillaDriver::bundle` stays as a driver once it only invokes Cargo and copies the
  executable.
- Keep wasm-bindgen staging and browser smoke coverage (`scripts/browser-smoke.py`) in CI when
  browser tooling is present; verify the raw-wasm fallback warning path.

## 3. Future library features

Take these only after real applications show the need; each needs a written decision first:

- Reusable subtrees or multiple page mounts, with cross-table conflict and ancestor extractor rules.
- Kept-alive pages, parallel outlets, or in-place layout updates when identity captures change.
- Derive helpers for repeated `FromRef`/`Extractor`/`LayoutOwner` projections.
- Cross-reducer coordination helpers inside the root state scope and a small `LoadState<T>` helper if
  the handwritten patterns repeat.
- Development inspection through an opt-in message observer.

## 4. Hot reload and delivery future work

- Hot reload remains a standalone, driver-independent design ([Hot reload](hot-reload.md)); the CLI
  does not own it and the driver contract does not include it.
- Any development loop, static-file serving convention, or asset tooling for web apps belongs to
  applications, downstream drivers, or companion tools. If asset bundling ever returns as a
  metaframework feature, it needs a real downstream delivery pipeline rather than a library
  abstraction (D70).
- Deployment, installers, and mobile/embedded drivers remain out of scope until local bundles are
  solid.

## Cross-cutting gates

- `cargo test --workspace`, `cargo clippy --workspace --all-drivers -- -D warnings`, `cargo fmt --all
  --check`, and `./scripts/check-deps.sh`.
- Field Notes app crate depends only on `sundae`; its custom iced launcher builds with no driver or
  CLI crate in its dependency tree.
- Native headless route check, vanilla bundle, web bundle, and browser smoke when Chromium is
  available.
- `trybuild` tests for generated trait and macro diagnostics.
- Documentation kept current with generated API names; design text does not promise syntax that the
  macros do not implement.
