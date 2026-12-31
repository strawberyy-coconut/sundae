# Native driver

`sundae-vanilla-driver` is a downstream crate that hosts the same Sundae application on a native
desktop window. It depends on the library only through the public `sundae` facade (D69).

## Hosting

The driver supplies the native iced runtime and windowing setup:

- `run_app::<App>(WindowConfig::new("Title"))` builds a native iced application whose state is the
  generated app plus a `NativeHistory`, drives each turn through `HostedApp`, flushes pending
  history actions, and folds `NativeHistory` events back into the app.
- `run` and `run_with_subscription` are low-level iced application helpers; `iced` is re-exported
  for hosts that need widget or configuration types.
- `WindowConfig` is a typed Rust builder (`title`, default `"Sundae"`); there is no config file.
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

## Building and running

Building, packaging, and running are ordinary Cargo and application concerns (D80):

- `cargo run --manifest-path examples/field-notes/native/Cargo.toml` starts the app;
- release builds, installers, code signing, and app bundles belong to the application or external
  tooling.

The driver provides no build command, bundle output, or configuration for those.

## Deferred

- Persistent state storage trait and implementation (the only planned driver extension).
- Installers, code signing, and app bundles.
- Mobile and embedded-native drivers; they would be new downstream drivers with their own hosts.
- Accessibility beyond what iced and the platform windowing integration provide.
