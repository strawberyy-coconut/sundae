# Web driver

`sundae-web-driver` is a downstream metaframework crate that delivers the same Sundae application
and iced UI as wasm, running on iced’s existing browser path: winit’s web driver and wgpu on WebGL,
drawing to a canvas. It depends on the library only through the public `sundae` facade (D69) and
adds routing-side hosting, browser history, wasm staging, and bundling around that stack. It does
not introduce a second rendering backend.

## One web presentation path

There is one web presentation path: iced’s canvas renderer. Pages, layouts, and views look and
behave as they do under iced’s renderer and input model. There is no renderer choice, no feature
matrix of presentation backends, and no separate widget protocol.

The wasm build enables iced’s `wgpu-bare`, `webgl`, `web-colors`, and `fira-sans` features so the
browser always targets the WebGL2 canvas path and has a bundled fallback font (browser wasm has no
system font database).

## Hosting

- On `wasm32`, `run_app::<App>()` is the standard browser host: it owns a `WebHistory` over
  `BrowserWindowBackend`, creates the generated app with `HostedApp::create()`, visits the current
  location, wraps app messages so the iced runtime can also poll history events, maps generated
  subscriptions into the host subscription, and drains history actions. Generated web entrypoints
  only call this function.
- `run` and `run_with_subscription` are low-level iced browser application helpers; `iced` is
  re-exported.
- `WebHistory<B>` implements `sundae::History` over a `BrowserHistoryBackend`:
  `MemoryHistoryBackend` is for host tests; `BrowserWindowBackend` uses `window.history` and
  `popstate` (wasm only). `push`/`replace` map to `history.pushState`/`replaceState`; back/forward
  call browser history and let the resulting event drive resolution.
- The router resolves a path, runs guards, and only then updates the browser location and the
  mounted tree. Same-page navigation preserves layout instances as described in
  [Layouts](../layouts.md); opening a location in a new context starts from that path through the
  same matching and guards.

## Build and bundle

`WebBuild::new(manifest_path)` is the typed builder; `WebDriver` exposes the same options for the
CLI. Options: `output_dir` (default `dist/web`), `profile`, `title`, `public_path`, `package`,
`binary`, `features`, `no_default_features`, and `wasm_bindgen_program` (also `WASM_BINDGEN` env or
`PATH`).

A web bundle:

1. compiles the package for `wasm32-unknown-unknown` with Cargo into
   `target/sundae-web-driver-build`;
2. runs `wasm-bindgen --target web --no-typescript` when the CLI is available, staging
   `<binary>.js` and `<binary>_bg.wasm`; if it is missing or not applicable the driver logs a
   warning and stages the raw wasm module as a fallback (CLI errors fail the build);
3. writes the wasm module, `bootstrap.js`, and a minimal `index.html` hosting document with a
   `sundae-canvas` element into a staging directory;
4. atomically replaces the output directory with the staged files.

No asset directory is copied (D70). The output is a self-contained static folder with a known
document entry point and no runtime CDN dependency. The hosting document contains only what is
needed to mount the iced canvas and load the wasm module; it is driver scaffolding, not an
application view layer.

The hosting document references `bootstrap.js` through the configured `public_path` prefix
(`/bootstrap.js` by default). `bootstrap.js` resolves the wasm module and wasm-bindgen glue relative
to `import.meta.url` and dynamically imports the glue when present before falling back to raw wasm
instantiation. This keeps nested client routes such as `/notes/5` loading the right script even
though the document URL is deeper than the root.

Client-side routes must be loadable directly when served by a static host (`/about`, `/notes/2`).
The bundle does not include a dev server; the serving host must provide the usual
single-page-application fallback to `index.html` for extensionless or HTML-accepting navigations
while keeping missing files with extensions as 404s.

## CLI

`sundae bundle --driver web --manifest-path <Cargo.toml>` selects `WebDriver`
(`CompileTargetRequirement::Exact("wasm32-unknown-unknown")`), validates the manifest, invokes
`WebBuild`, logs a warning if wasm-bindgen glue was not generated, and reports the output files.
There is no `sundae dev`, watcher, reload endpoint, or dev server in the CLI (D63, D64); serving a
bundle is ordinary static hosting or application tooling. Hot reload is a future driver-independent
design ([Hot reload](../hot-reload.md)).

## Platform I/O

The web driver supplies the iced canvas host, browser history implementation, and delivery
pipeline. It ships no storage, HTTP, clipboard, or timer providers (D62) and no asset fetch helper
(D70). Applications use browser crates such as `gloo` and `web-sys` directly, or wrap them in their
own platform module when sharing code with native. Browser runtime permissions, such as clipboard
access, are handled by the application as ordinary messages.

## Deliberately absent

- Renderer selection or multiple web presentation backends.
- A browser-native control layer; UI and input are owned by iced.
- Server-side rendering and hydration.
- A production application server or dev server. The output is static files; server APIs and
  development serving belong to the application, its deployment, or external tooling.
- Asset pipelines or hashed asset copying (D70).

These are boundaries of this driver, not claims that other delivery models could never be added.
Adding one would be a new downstream driver or an explicit build option, not an implicit fallback
behind the existing web driver.
