# Native driver

`sundae-vanilla-driver` is a downstream crate that hosts the same Sundae application on a native
desktop window. It depends on the library only through the public `sundae` facade (D69).

## Hosting

The driver supplies the native iced runtime and windowing setup:

- `run_app::<App>(WindowConfig::new("Title"))` builds a native iced application whose state is the
  generated app plus a `NativeHistory`, drives each turn through `HostedApp`, flushes pending
  history actions, and folds `NativeHistory` events back into the app. Boot uses
  `HostedApp::visit_and_flush`, and the history-event loop flushes after each event.
- `run` and `run_with_subscription` are low-level iced application helpers and take the same
  `WindowConfig`; `iced` is re-exported for hosts that need widget or configuration types.
- `WindowConfig` is a typed Rust builder (title, default `"Sundae"`). `with_font(bytes)` registers an
  application-supplied font (usually `include_bytes!`) and `with_default_font(font)` selects the
  default font; there is no config file.
- `--headless` (or `SUNDAE_HEADLESS`) resolves the initial location through the same app without
  opening a window and prints `resolved <location>` for CI checks.

The native driver does not copy an asset directory into the executable or beside it, and ships no
storage, HTTP, TLS, clipboard, or clock providers (D62, D70). Applications own static files and
platform I/O through their chosen crates (`ureq`/`reqwest`, `arboard`, `std::time`, and so on).

## History and startup

`NativeHistory` is an in-process history stack over `sundae::MemoryHistory`:

- the initial location comes from the first non-flag command-line argument, or `/`;
- `push`, `replace`, and `back`/`forward` update the stack and cursor;
- back/forward and `external_navigation` queue `HistoryEvent`s, which the host folds back through
  `handle_history_event` and then flushes through `flush_history`;
- a guard redirect during the initial `visit` records `HistoryAction::Replace`; the boot helper
  `visit_and_flush` applies it so the stack does not keep pointing at the denied location.

A native application has no address bar; desktop integrations that accept a path or custom URL on
launch feed it through the same route resolver and guards as any other navigation.

## Building and running

Building, packaging, and running are ordinary Cargo and application concerns (D80):

- `cargo run -p field-notes-native` starts the app;
- release builds, installers, code signing, and app bundles belong to the application or external
  tooling.

The driver provides no build command, bundle output, or configuration for those.

## App-owned sidecar assets

The driver copies nothing beside the executable and provides no asset API (D70). The validation
apps (`examples/field-notes/app/src/assets.rs`, `examples/ledger/app/src/assets.rs`) demonstrate the
recommended lookup order:

1. an explicit environment override (`FIELD_NOTES_ASSETS` / `LEDGER_ASSETS`) is authoritative and is
   the only directory searched when set;
2. `<executable dir>/assets/<file>` for a copied deployment folder;
3. the crate's `assets/` directory during development only (debug builds);

Missing files are reported as errors by the app, and release builds never read the build machine's
source tree.

## Time and timers

The native driver enables iced's `thread-pool` executor, whose `time` module is empty:
`iced::time::every` and similar helpers are not available to apps by default. Time remains
app-owned (D62). An app that needs a clock either:

- implements its own timer stream or thread + channel future without extra framework support
  (`examples/ledger/app/src/ticker.rs` and `examples/field-notes/app/src/routes/pages/overview.rs`),
  or
- adds a direct `iced` dependency with the `tokio` or `smol` feature, which enables iced's
  time-capable executor backend.

The driver does not enable a runtime by default so apps that do not need timers stay lean.

## Deferred

- Persistent state storage trait and implementation (the only planned driver extension).
- Installers, code signing, and app bundles.
- Mobile and embedded-native drivers; they would be new downstream drivers with their own hosts.
- Accessibility beyond what iced and the platform windowing integration provide.
