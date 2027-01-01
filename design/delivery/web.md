# Web driver

`sundae-web-driver` is a downstream crate that hosts the same Sundae application and iced UI as
wasm, running on iced’s existing browser path: winit’s web driver and wgpu on WebGL, drawing to a
canvas. It depends on the library only through the public `sundae` facade (D69) and adds browser
history and wasm hosting around that stack. It does not introduce a second rendering backend.

## One web presentation path

There is one web presentation path: iced’s canvas renderer. Pages, layouts, and views look and
behave as they do under iced’s renderer and input model. There is no renderer choice, no feature
matrix of presentation backends, and no separate widget protocol.

The wasm build enables iced’s `wgpu-bare`, `webgl`, `web-colors`, and `fira-sans` features so the
browser always targets the WebGL2 canvas path and has a bundled fallback font (browser wasm has no
system font database).

## Hosting

- On `wasm32`, `run_app::<App>(WebConfig::new())` is the standard browser host: it owns a
  `WebHistory` over `BrowserWindowBackend`, creates the generated app with `HostedApp::create()`,
  boots with `visit_and_flush` (applying an initial guard redirect as a history replace), wraps app
  messages so the iced runtime can also poll history events, maps generated subscriptions into the
  host subscription, and drains history actions. Generated web entrypoints only call this function.
- `WebConfig` is a typed Rust builder. `with_font(bytes)` registers an app-supplied font
  (typically `include_bytes!`) alongside the bundled fallback and `with_default_font(font)` selects
  the default font. `WebConfig::new()` registers no extra fonts and keeps the bundled fallback.
- `run` and `run_with_subscription` are low-level iced browser application helpers and take the
  same `WebConfig`; `iced` is re-exported.
- `WebHistory<B>` implements `sundae::History` over a `BrowserHistoryBackend`:
  `MemoryHistoryBackend` is for host tests; `BrowserWindowBackend` uses `window.history` and
  `popstate` (wasm only). `push`/`replace` map to `history.pushState`/`replaceState`; back/forward
  call browser history and let the resulting event drive resolution.
- The router resolves a path, runs guards, and only then updates the browser location and the
  mounted tree. Same-page navigation preserves layout instances as described in
  [Layouts](../layouts.md); opening a location in a new context starts from that path through the
  same matching and guards.

## Build and hosting are application-owned

The driver does not compile wasm, stage bundles, write HTML, or serve files (D80). The application
owns those pieces, just as it owns its static files (D70):

- A hosting document with a `sundae-canvas` element and a small module script that initializes the
  wasm-bindgen output. A minimal example lives in `examples/guestbook/site/`. The app-owned server
  crate in `examples/guestbook/` uses `build.rs` to build the sibling `app/` wasm crate into a
  separate target directory, run `wasm-bindgen`, and embed the staged files into its axum binary;
  the app crate never depends on the server crate.
- Ordinary build commands: `cargo build --target wasm32-unknown-unknown` and
  `wasm-bindgen --target web --no-typescript --out-dir <dir> --out-name <name> ...`, followed by
  serving the output with any static file host.
- Client-side routes must be loadable directly when served (`/about`, `/notes/2`). The serving host
  provides the usual single-page-application fallback to `index.html` for extensionless or
  HTML-accepting navigations while keeping missing files with extensions as 404s.

Hot reload is a future driver-independent design ([Hot reload](../hot-reload.md)); neither the
driver nor the library owns a dev server or watcher.

## Platform I/O

The web driver supplies the iced canvas host and browser history implementation. It ships no
storage, HTTP, clipboard, or timer providers (D62) and no asset fetch helper (D70). Applications use
browser crates such as `gloo` and `web-sys` directly, or wrap them in their own platform module when
sharing code with native. Browser runtime permissions, such as clipboard access, are handled by the
application as ordinary messages.

The web host's initial boot uses `HostedApp::visit_and_flush`, so a guard redirect on a direct load
replaces the denied URL before the first frame; browser back/forward events are flushed after each
`HistoryEvent`, so redirects during popstate also update the URL.

The single planned future driver extension is persistent state storage through a library-defined
trait implemented by each platform driver.

## Deliberately absent

- Renderer selection or multiple web presentation backends.
- A browser-native control layer; UI and input are owned by iced.
- Server-side rendering and hydration.
- A bundler, wasm-bindgen staging, dev server, watcher, or generated hosting document.
- Asset pipelines or hashed asset copying (D70).

These are boundaries of this driver, not claims that other delivery models could never be added.
Adding one would be a separate downstream tool, not an implicit fallback behind the web driver.
