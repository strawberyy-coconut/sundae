# Guestbook findings (web / `sundae-web-driver`)

Validated on Linux with wasm32-unknown-unknown + `wasm-bindgen 0.2.131` staged by the server
crate's `build.rs` (previously a standalone build script) and headless Chromium 156 / chromedriver
over WebDriver against the app-owned axum host server:

- `/` booted a WebGL2 canvas (`WebGL 2.0 (OpenGL ES 3.0 Chromium)`), title `Guestbook`, with the
  app-supplied Cantarell font registered through `WebConfig`.
- `GET /assets/messages.json` → 200 with 3 messages; `GET /assets/stamp.png` → 200 `image/png`.
- `GET /messages/2` (deep link) → 200 `text/html` (SPA fallback); `GET /assets/missing.png` → 404.
- Direct load of `/compose?from=deep#top` booted the app and replaced the browser URL with
  `/login?next=%2Fcompose%3Ffrom%3Ddeep%23top` within 2 s (finding 1 resolved and verified).
- Host-side flow tests (`cargo test -p guestbook-app`) pass for: initial redirect recording +
  `visit_and_flush`, typed return-target parsing, query/fragment preservation, sign-in then guarded
  navigation, and local entries. Page tests cover login return-to and wall filter commands.
- `cargo clippy -p guestbook-app --target wasm32-unknown-unknown -- -D warnings` and `cargo clippy -p guestbook-server -- -D warnings`
  passes.

## Findings and resolutions

1. **HIGH — Initial load of a guarded route did not update history — resolved (D82).**
   `Runtime::visit` now records `HistoryAction::Replace(resolved_location)` whenever guard
   resolution changes the target (route, query, or fragment), before init settlement. The host
   contract adds `HostedApp::visit_and_flush(history)` (`visit` + `flush_history`); both built-in
   hosts boot with it and the custom Ledger driver removed its workaround. `sundae-web-driver`'s
   boot and history drain apply it, so a direct `/compose?...` load replaces the browser URL with
   `/login?next=…` (verified in Chromium above). Native's history-event loop also flushes after each
   event.

2. **MEDIUM — Guard redirects did not carry the intended destination — resolved (D81).**
   `Guard::RedirectTo(NavTarget)` carries an explicit route, query, and fragment;
   `RouteInfo::location()` rebuilds the attempted canonical location; the generated
   `Route::parse_target` decodes a location into a typed target; and `Cmd::replace_to` navigates
   back to it. Guestbook's guard redirects to `/login?next=<attempted location>` and login replaces
   itself with the decoded target after sign-in. Verified reload-safe in Chromium and covered by
   `initial_guard_redirect_records_replace_with_return_target`,
   `return_target_parses_into_a_typed_nav_target`, and the login page tests (including invalid
   `next`).

3. **MEDIUM — No command to change query/fragment from inside a page — resolved (D81).**
   `Cmd::push_to(NavTarget)` / `Cmd::replace_to(NavTarget)` set explicit query and fragment (absent
   parts clear them) while `Cmd::push` / `replace` keep preserving them. `NavTarget::with_param`
   percent-encodes pairs and `with_query` accepts raw queries. Guestbook's wall filter buttons use
   these to change `filter`/`sort` in-app without remounting the page; `Nav::PushTo`/`ReplaceTo` are
   covered by core unit tests and a generated-app runtime test proving the query/fragment update and
   page instance preservation.

4. **MEDIUM (asset convention) — Root-absolute URLs and staging are app-owned — documented (D84).**
   Fetched assets use `/assets/...` so nested routes resolve them; serving under a sub-path still
   needs an app-owned base-path convention (recorded in `design/open-questions.md`). The server
   crate's `build.rs` builds the app subcrate for wasm, runs `wasm-bindgen`, and embeds the staged
   files into the axum server binary (`src/main.rs`), preserving SPA fallback and real 404s for
   missing files; no driver build/asset support is needed.

5. **LOW — No `run_app` hook for an application font — resolved (D83).**
   `sundae-web-driver` adds `WebConfig::new().with_font(bytes).with_default_font(font)`;
   `run_app::<App>(WebConfig)` and the low-level `run` / `run_with_subscription` helpers all take
   it. The bundled `fira-sans` remains the fallback. Guestbook embeds Cantarell (with its OFL
   license file) and boots in headless Chromium with it as the default font.

6. **Verified — image support needs no driver change.**
   `sundae::widget::image` plus `Handle::from_bytes` compiled and rendered in wasm because the
   facade's `iced-widget` dependency enables the `image` feature; fetched PNG bytes become an iced
   handle once and are stored in the root state scope. `include_bytes!` assets need no server entry.

7. **Verified — stale page-owned results and shared root-owned fetch behave as designed.**
   The wall's seed fetch is started by a page message but owned by the root state, so it completes
   across navigation. The compose preview is a page task with a 2 s JS timer and browser `fetch`;
   navigating away discards the result because the page instance is gone.
