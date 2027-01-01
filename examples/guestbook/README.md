# Guestbook — web validation app

Guestbook is the **web-only** validation app for the `sundae-web-driver`. It exercises browser
history, direct deep links and reloads, query/fragment handling, a guarded route, fetched static
assets, an embedded contrast asset, and stale page-owned async results.

| Path | Role |
|---|---|
| `Cargo.toml`, `src/main.rs` | `guestbook-server`: the main crate. An app-owned axum server with SPA fallback for extensionless client routes and real 404s for missing files. |
| `build.rs` | Bundles the app crate into the server binary: builds `app/` for wasm with a separate target directory, runs `wasm-bindgen`, and embeds the staged files via `include_bytes!`. The app does not depend on the server, so there is no recursion. |
| `app/` | `guestbook-app` subcrate: application model (`src/lib.rs`) and wasm launcher (`src/main.rs`, binary `guestbook`) in one crate. Depends on `sundae` (plus `serde`/`serde_json` for the fetched seed, and browser crates + `sundae-web-driver` behind `cfg(target_arch = "wasm32")`). |
| `site/` | App-owned hosting document (`index.html`, `bootstrap.js`) bundled into the server. |
| `app/assets/messages.json`, `stamp.png` | Fetched at runtime from `/assets/...`; bundled into the server binary by `build.rs`. |
| `app/assets/badge.png` | Embedded at compile time with `include_bytes!` on the About page. |
| `app/assets/GuestbookSans.ttf` | App-supplied font (Cantarell, SIL OFL in `Cantarell-OFL.txt`) registered through `WebConfig::with_font` and selected with `with_default_font` in the wasm launcher. |

## What this app validates

- **Browser hosting and history:** `sundae-web-driver::run_app`, `WebHistory` over
  `BrowserWindowBackend`, browser back/forward (`popstate` polling), and shell Back/Forward commands
  through `Cmd::back()` / `Cmd::forward()`.
- **Deep links and reloads:** `/messages/{id}` and `/compose` load directly through the host
  axum server's SPA fallback; missing files with extensions remain real 404s.
- **Query and fragment:** `Query<WallQuery>` parses `?filter=...&sort=...` and `RouteInfo` exposes
  `#fragment`. The wall's All/Pinned/Newest/Clear buttons change the query in-app with
  `Cmd::push_to(NavTarget)`; `Cmd::push` navigations preserve the current query and fragment.
- **Guard redirect and return-to:** `/compose` is guarded by `require_signed_in`, which returns
  `Guard::RedirectTo(NavTarget::new(Route::LoginPage).with_param("next", &info.location()))`. The
  login page parses `next` with `Route::parse_target`, sends the root-state sign-in message, and
  replaces the login entry with the typed target via `Cmd::replace_to` in one command batch. The
  upstream drain runs before navigation resolution, so the guard allows the destination in the same
  turn; keeping `next` in the URL makes the flow reload-safe. Initial guarded loads record
  `HistoryAction::Replace` and boot with `HostedApp::visit_and_flush`.
- **Fetched vs. embedded assets and fonts:** the wall fetches `/assets/messages.json` and
  `/assets/stamp.png` through `web-sys` `fetch`, builds an iced image `Handle` from the fetched
  bytes, and shows it; the About badge is compiled in with `include_bytes!` and needs no server
  entry. The app-owned Cantarell font is embedded via `include_bytes!` and registered through
  `WebConfig::with_font` / `with_default_font`.
- **Shared vs. page-owned async:** the wall's seed load is owned by the root state scope and
  survives navigation. The compose preview delays 2 s, then fetches; leaving `/compose` before it
  finishes drops the result.
- **No private API:** the app never imports `sundae::__private`.

## Routes

| Path | Page |
|---|---|
| `/` | Wall: query/fragment display, shared fetch status, entries, fetched stamp image |
| `/messages/{id}` | Detail with `Path<u64>` capture and direct deep-link target |
| `/login` | Guard redirect target; signs in as Ada and continues to `/compose` |
| `/compose` | Guarded composer: validated draft, 2 s preview fetch, post to wall |
| `/about` | Embedded badge and text |

## Build, serve, and run

Prerequisites: the `wasm32-unknown-unknown` target and a matching `wasm-bindgen` CLI (`0.2.131`
is the locked version). From the repository root:

```sh
cargo run -p guestbook-server
# optional port: cargo run -p guestbook-server -- 8080
```

The server crate's `build.rs` compiles the `app/` subcrate for wasm into a separate target
directory (`target/guestbook-app`), runs `wasm-bindgen`, and embeds the output plus `site/` and the
fetched assets into the server binary. There is no recursion because the app crate does not depend
on the server crate; the relationship is only a build-time bundle step.

Then open <http://127.0.0.1:8080/>. A static host without fallback can still run the app from `/`,
but direct reloads of `/messages/2` or `/compose` need the extensionless-path fallback that the
axum server demonstrates.

## Manual validation checklist

1. **Fetched assets:** open `/`; the wall shows "Fetching …", then 3 fetched entries and the stamp
   image; the shell status shows `seed: loaded 3 entries`. Stop the server or request
   `/assets/missing.png` and confirm missing files return 404.
2. **Deep link + reload:** open `/messages/2` directly, reload the browser: the same message renders
   from the fetched seed.
3. **Query/fragment:** open `/?filter=pinned&sort=new#list`; the wall shows the parsed filter/sort
   and fragment. Open a message and press Back: query/fragment are preserved. Browser back/forward
   buttons and shell Back/Forward both resolve through history.
4. **Guard redirect + return-to:** open `/compose?from=deep#top` directly. The app resolves to
   Login and the browser URL is replaced with `/login?next=%2Fcompose%3Ffrom%3Ddeep%23top`;
   reloading keeps the return target. Click "Sign in as Ada and continue": the guard allows
   `/compose?from=deep#top` on the first attempt via a history replace, and the shell shows the
   signed-in user. Posting returns to the wall and appends a local entry.
   Open `/login?next=%2Fnot-a-route` and sign in to see the invalid return-link error without
   navigation.
5. **Stale page task:** on `/compose`, press "Preview fetched seed (2s delay)", immediately click a
   shell nav button (for example About), wait 3 s, return to Compose: no preview appears. If you stay
   on Compose, the JSON preview appears after 2 s.
6. **Embedded contrast:** open About; the badge renders without any `/assets/badge.png` request.

Fetched files must use root-absolute URLs (`/assets/...`) because nested routes such as
`/messages/2` would otherwise resolve relative paths under `/messages/`.

## Findings

All findings from the first validation pass are resolved in the library and drivers (D81–D83); see
[`FINDINGS.md`](FINDINGS.md) for the resolutions and verification results. The app-owned staging,
serving, base-path, and asset conventions remain application responsibilities (D80, D84).
