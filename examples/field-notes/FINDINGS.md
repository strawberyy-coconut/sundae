# Field Notes findings (native / `sundae-vanilla-driver`)

Validated on Linux against the workspace crates: `cargo test -p field-notes-app`,
`cargo run -p field-notes-native -- --headless /notes/2` (prints `resolved /notes/2`), a copied-folder
run of the built binary with `assets/welcome.txt` next to it, and a windowed `xvfb-run` launch with
the app-owned Cantarell font registered through `WindowConfig::with_font` / `with_default_font` that
stayed alive for the 6 s window without errors. Interactive checks are covered by the checklist in
the README.

## Verified

- Native `run_app`, `WindowConfig` (including fonts), `NativeHistory`, and `--headless` work with an
  app whose dependency tree contains only `sundae` (plus `futures` for the timer channel).
- A page-owned `Task::future` result is dropped when the page unmounts; nothing from a previous
  Overview instance leaks into a new one.
- Page-local form validation keeps invalid input out of root shared state.
- The app and launcher compile without importing `sundae::__private`.
- Sidecar asset loading works from `CARGO_MANIFEST_DIR` during development and from
  `<exe dir>/assets/` in a copied folder, with `FIELD_NOTES_ASSETS` as an authoritative override.
- A custom font asset loads natively through `WindowConfig` (D83).

## Findings and resolutions

1. **Native time helpers are unavailable with the driver's iced feature set — resolved by decision
   (D84).**
   `sundae-vanilla-driver` enables iced's `thread-pool` executor, and iced's thread-pool backend
   exposes an empty `time` module: `iced::time::sleep` / `every` are not available to native apps.
   The driver stays lean and does not enable a runtime by default. The slow task now spawns a
   thread and awaits a `futures::oneshot` channel instead of calling `std::thread::sleep` inside
   the future (so the executor thread is not blocked). The app-owned stream/timer pattern and the
   option of enabling iced's `tokio`/`smol` feature directly are documented in
   `design/delivery/native.md`.

2. **Asset path resolution boilerplate and manifest fallback masking — resolved in the example and
   documented (D84).**
   The three-step lookup is repeated in Ledger's `assets.rs`; no framework asset abstraction is
   introduced (D70). Both examples now treat the environment override as authoritative and restrict
   the `CARGO_MANIFEST_DIR` fallback to debug builds, so release builds and explicitly-overridden
   directories report missing files instead of reading the build machine's source tree. The
   convention is documented in `design/delivery/native.md`.

3. **`--headless` reports only the resolved route (informational).**
   It remains a useful CI check for matching and guards; asset errors print to stderr from page
   `init`. No host feature is needed.
