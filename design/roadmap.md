# Roadmap

Sundae is split into a library for iced and lean downstream platform drivers (D69). Assets are
removed from both layers (D70), the library's host seam is the asset-free `HostedApp` contract
(D71), and bundling plus the CLI are removed (D80). This page records what is implemented and the
order for the next work; each step should produce tests the next step depends on.

## Current state

The library is implemented and tested:

- Route tree, `sundae-routing` path rules, matchit validation, reverse routing, and instance chains.
- Commands, navigation intents (including explicit `NavTarget` query/fragment targets), turn ordering,
  ancestor message draining, and stale-result rejection.
- Guard return-to via `Guard::RedirectTo`, `RouteInfo::location()`, and generated
  `Route::parse_target`; initial/external guard redirects record `HistoryAction::Replace` and hosts
  boot with `HostedApp::visit_and_flush`.
- `routes!` topology macro with compile-fail coverage, hidden generated internals, root state scope support, and explicit-effect command aliases.
- Layouts, extractors (`FromRef`, `Scope`, `Path<T>`, `PathTail`, `Query<T>`, `RouteInfo`), guards,
  the root shared-state scope, and owner-scoped commands.
- `History`/`HistoryAction`/`HistoryEvent`/`MemoryHistory`, `HostedApp`, `RuntimeApp`, and iced
  `Task`/`Subscription` plumbing.
- `examples/ledger/driver`: a custom third driver crate outside `crates/sundae-drivers/`, built on
  the public facade plus iced, with a typed `Config` and a file-persisted `History`.

The platform drivers are implemented and tested:

- `sundae-vanilla-driver`: `NativeHistory`, iced window hosting, `run_app`/`WindowConfig`, and
  headless route check.
- `sundae-web-driver`: `WebHistory`/browser history backends and wasm iced WebGL hosting with
  `run_app(WebConfig)`; both drivers expose typed font configuration (`with_font`,
  `with_default_font`).
- Three single-driver validation apps live under `examples/`: Field Notes (native only), Guestbook
  (web only), and Ledger (custom driver under `examples/ledger/driver`). Each owns its assets and
  build/serve files and records results in its own `FINDINGS.md`.

Removed and not planned to return inside the library: `sundae-kit`, platform capability traits and
providers, the `sundae-build` hook engine, `sundae.toml` and config tables, asset macros and
strategies, the dev server/supervisor, the external driver process protocol, bundling, the bundle
CLI, and the generic delivery-driver contract (D61–D72, D80).

## 1. Library API audit

- Re-review the public `sundae` surface: anything only a platform driver needed that leaked into the
  facade, hidden `__private` items that downstream examples accidentally rely on, and unused
  re-exports.
- Settle the `HostedApp` name and shape; decide whether a host loop example belongs in rustdoc.
- Add compile-fail coverage for the asset-free extractor set and the simplified `HostedApp::create`
  signature.
- Keep the facade description and rustdoc free of platform-driver language: `sundae` is a library
  for iced; drivers are downstream.

## 2. Driver boundary

- Keep driver crates lean: hosting + `History` now, with persistent state storage as the only
  planned future driver feature.
- Design the persistent state storage trait in the library (following the `History` pattern) only
  when real applications need it; platform drivers then implement it.
- Decide whether a downstream umbrella crate is warranted now that `field-notes` depends on a driver
  crate directly.
- Keep the Guestbook web launcher's app-owned HTML/bootstrap, build script, SPA-fallback server, and
  manual build instructions working as the reference for hosting without a bundler.

## 3. Future library features

Take these only after real applications show the need; each needs a written decision first:

- Reusable subtrees or multiple page mounts, with cross-table conflict and ancestor extractor rules.
- Kept-alive pages, parallel outlets, or in-place layout updates when identity captures change.
- Derive helpers for repeated `LayoutOwner` projections.
- Cross-reducer coordination helpers inside the root state scope and a small `LoadState<T>` helper if
  the handwritten patterns repeat.
- Development inspection through an opt-in message observer.

## 4. Hot reload and future work

- Hot reload remains a standalone, driver-independent design ([Hot reload](hot-reload.md)); drivers
  do not own it.
- Any development loop, static-file serving convention, or asset tooling for web apps belongs to
  applications or companion tools. Bundling is out of scope (D80).
- Persistent state storage remains the only planned driver feature; deployment, installers, and
  mobile/embedded hosts are out of scope until needed.

## Cross-cutting gates

- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all
  --check`, and `./scripts/check-deps.sh`.
- Field Notes app crate depends only on `sundae`; its custom iced launcher builds with no driver
  crate in its dependency tree.
- Native headless route check and web example wasm check when the target is available.
- `trybuild` tests for generated trait and macro diagnostics.
- Documentation kept current with generated API names; design text does not promise syntax that the
  macros do not implement.
