# Ledger findings (custom driver / `examples/ledger/driver`)

Validated on Linux: `cargo test -p ledger-app -p ledger-driver` (asset fallback, form validation,
amount parsing, and three `PersistentHistory` tests pass), `cargo run -p ledger-launcher --
--headless /entries/2` writes `examples/ledger/launcher/ledger-history.txt`, a second `--headless`
run with no path restores and prints `resolved /entries/2`, and a windowed `xvfb-run` launch of the
custom driver with the app-supplied Cantarell font registered through `Config::with_font` /
`with_default_font` stayed alive for the 6 s window without errors. Interactive checks are covered
by the README checklist.

## Verified

- A complete third driver lives outside `crates/sundae-drivers/` using only the public `sundae`
  facade plus `iced`. No library or macro change was needed for the driver crate, app crate, or
  launcher.
- Public API consumed by the driver: `HostedApp` (`create`, `visit_and_flush`, `location`,
  `update_with_effects`, `flush_history`, `handle_history_event`, `take_pending_tasks`, `view`),
  `RuntimeApp::subscriptions`, `History`, `HistoryEvent`, and re-exported `Task`/`Subscription`
  types. No `sundae::__private` items are imported anywhere in `examples/ledger`.
- `PersistentHistory` round-trips entries and cursor through a plain text file, emits events for
  back/forward, persists cursor moves, and falls back cleanly on missing/corrupt files.
- A page-owned subscription built from an app-owned thread + `futures` stream compiles and is
  dropped with the page instance (the ticker thread exits when its channel receiver closes).
- Sidecar and embedded assets both work with a driver that has no asset API at all; fonts are
  configured through the typed `Config` builder.

## Findings and resolutions

1. **HIGH — Initial `visit` guard redirects needed host reconciliation — resolved (D82).**
   `Runtime::visit` now records `HistoryAction::Replace(resolved_location)` when guard resolution
   changes the target, and `HostedApp::visit_and_flush` does `visit` + `flush_history`. The custom
   driver calls it in boot and headless paths and no longer compares locations manually. The same
   helper is used by both built-in hosts; Guestbook's browser check confirms the URL is replaced.

2. **MEDIUM — Host loop plumbing is duplicated across drivers — reduced, remains driver-owned.**
   Boot reconciliation is now one library-provided call (`visit_and_flush`) instead of copied
   workaround logic, but each driver still owns its ~60-line update/subscription/view/history-drain
   loop. That is intentional: the library does not own an event loop, and no private API is needed.

3. **MEDIUM — No native time backend in the driver's iced features — resolved by decision (D84).**
   The driver stays on iced's `thread-pool` backend without a time module and does not enable a
   runtime by default. Ledger's ticker (app-owned thread + `futures` channel stream returned from
   `Subscription::run_with`) is the documented app-owned stream pattern; apps can instead add a
   direct `iced` dependency with `tokio`/`smol` features when they want iced time helpers.

4. **LOW — Sidecar asset lookup boilerplate — resolved in the examples and documented (D84).**
   Both `assets.rs` files now make the environment override authoritative and restrict the
   `CARGO_MANIFEST_DIR` fallback to debug builds; the lookup convention is documented in
   `design/delivery/native.md`.

5. **LOW — Driver `Config` is a plain typed builder; font hook added (D83).**
   `Config::new(title).with_history_file(path).with_window_size(w, h).with_font(bytes)
   .with_default_font(font)` compiles outside the crate. `run_app` applies the fonts and window
   settings; the low-level `run`/`run_with_subscription` helpers take `Config` too (the
   `history_file` field is used only by `run_app`). No config file or library involvement is needed.
