# Native driver

`sundae-vanilla-driver` is a downstream metaframework crate that hosts and bundles the same Sundae
application on a native desktop window. It depends on the library only through the public `sundae`
facade (D69).

## Hosting

The driver supplies the native iced runtime and windowing setup:

- `run_app::<App>(WindowConfig::new("Title"))` builds a native iced application whose state is the
  generated app plus a `NativeHistory`, drives each turn through `HostedApp`, flushes pending
  history actions, and folds `NativeHistory` events back into the app.
- `run` and `run_with_subscription` are low-level iced application helpers; `iced` is re-exported
  for hosts that need widget or configuration types.
- `WindowConfig` is a typed Rust builder (`title`, default `"Sundae"`); there is no config file
  (D65).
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
  `handle_history_event`.

A native application has no address bar; desktop integrations that accept a path or custom URL on
launch feed it through the same route resolver and guards as any other navigation.

## Bundle

`VanillaDriver` (name `vanilla`, `CompileTargetRequirement::Host`) invokes Cargo into an isolated
`target/sundae-vanilla-driver-build` directory, then copies the produced executable into the output
folder (default `dist/vanilla` beside the manifest unless the CLI overrides it).

`VanillaDriver` fields are typed Rust builders: `package`, `binary`, `features`, and
`no_default_features`. The request manifest must exist; `validate` fails early if it does not.
`bundle()` returns `BundleArtifacts` containing the copied executable with `package` and `binary`
metadata. No asset directory is copied.

A native bundle is intentionally small: once the executable is copied there is nothing else to
assemble. Development without the CLI is ordinary `cargo run` (optionally with `cargo watch` or an
editor task); the CLI has no dev server, watcher, or supervisor (D63, D64).

## Deferred

- Installers, code signing, and app bundles.
- Hot reload or restart-on-rebuild supervision in the CLI; the latter is ordinary external tooling.
- Mobile and embedded-native drivers; they would be new downstream drivers with their own hosts.
- Accessibility beyond what iced and the platform windowing integration provide.
