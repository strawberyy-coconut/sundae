# Web target

> **Note (current implementation):** parts of this document are superseded by decisions D63–D68 in [Decisions](../decisions.md). The CLI is a target-agnostic bundle tool, `sundae-target` exposes only `Target::bundle`, targets produce a bundle folder with `assets/`, hooks are `build.rs`, assets are cwd/URL descriptors, and hot reload is a future target-independent design ([Hot reload](../hot-reload.md)).


The web target delivers the same Sundae application and iced UI as wasm, running on iced’s existing
browser path: winit’s web driver and wgpu on WebGL, drawing to a canvas. Sundae adds routing,
history, assets, bundling, and the development loop around that stack. It does not introduce a second
rendering backend.

## One web presentation path

There is one web presentation path in this design: iced’s canvas renderer. Pages, layouts, and views
look and behave as they do under iced’s renderer and input model. There is no renderer choice
in `[target.web]`, no feature matrix of presentation backends, and no separate widget protocol.

The consequences are deliberate:

- Layout and painting come from iced.
- Keyboard, text input, IME, and pointer handling come from iced and its web windowing integration.
- Styling is iced's; views return ordinary iced elements.
- Accessibility follows what iced provides on the web canvas; the target does not claim native
  browser control semantics.

A web application uses the same page code as a native application. Target-specific code is limited to
the application's own platform code (for example browser storage or networking crates), not a
different way to declare views.

## Build

A web build:

1. validates target configuration and selects the web target;
2. runs hooks applicable to `web`;
3. hashes declared assets and generates the compile-time manifest for the selected profile;
4. compiles the application for `wasm32-unknown-unknown` with the target’s features, including the
   iced WebGL path and embedded asset identities;
5. runs wasm-bindgen and the chosen wasm initialization step;
6. writes the wasm module, JavaScript glue, and a minimal hosting document with a canvas element;
7. copies assets and writes the output asset manifest under the matching content-addressed names;
8. assembles the distribution directory.

The exact JS initialization tooling is an implementation choice; the design contract is that the CLI
produces a self-contained directory with a known document entry point and no runtime CDN dependency.

The hosting document contains only what is needed to mount the iced canvas and load the wasm module.
It is target scaffolding, not an application view layer. Application UI is written through pages,
layouts, and iced widgets.

## Assets and profiles

- **Release:** `AssetStrategy::HashedUrl`. Each referenced file is emitted under a content-addressed
  name. The wasm resolves logical assets using hashes embedded from the manifest generated before
  compilation; the output manifest records the same mapping. Unreferenced files are not copied
  merely because they sit in the assets directory.
- **Development:** assets resolve to unhashed logical paths served from the source location. Editing
  an image or font does not require rebuilding the wasm module; the browser requests the changed
  file on reload.

The asset directory may be based at a configured URL prefix. Resolution of an `Asset` includes that
base at build time rather than concatenating paths in page code.

## Driver and navigation

The web target implements the history `Driver` with the browser History API:

- the current path comes from the browser location;
- push and replace map to `history.pushState` and `history.replaceState`;
- back and forward call browser history and let the resulting event drive resolution;
- `popstate` becomes an external history event.

The router resolves a path, runs guards, and only then updates the browser location and the mounted
tree. During a development reload the initial location is read from the browser so the user returns to
the same route. Reload resets in-memory application state; persistent state belongs to the application's own
storage code.

`sundae_web_target::run_app::<App>()` is the standard browser host. It owns the `WebDriver`, wraps app
messages so the iced runtime can also poll history events, maps the generated subscriptions into the
host subscription, and ignores the iced result when called from the wasm-bindgen start entrypoint.
Generated web entrypoints only call this function; the host loop is not part of user code.

Generated route values produce same-page locations handled by this driver. A navigation intent does
not rely on a full page request, so navigation preserves layout instances as described in
[Layouts](../layouts.md). Opening a location in a new browser context starts the application from that
path through the same matching and guards.

## Development server

`sundae dev` for web serves the built directory and provides:

- unhashed asset paths from the project;
- a socket or long-poll channel carrying reload notifications;
- rebuild orchestration for Rust, hooks, and assets;
- clear failure output when a build fails, without replacing the last successful wasm with a broken
  artifact.

Rust changes trigger a rebuild of the wasm and a browser reload. Asset changes under the development
strategy can reload without recompiling Rust. Generated assets follow the same rule when a hook
declares them as outputs. A reload is a fresh wasm instance, not preserved page state.

The dev server binds to localhost by default. Exposing it on another interface is explicit target
configuration. It is not included in release artifacts and is not a general production web server;
the release output is static files a normal static host can serve.

Client-side routes must be loadable directly (for example `/about` or `/notes/2`, not only `/`). The
dev server falls back to the hosting `index.html` for extensionless paths or browser navigations that
accept HTML, while keeping missing files with extensions (such as `/missing.js`) as 404s. Production
static hosts need the same single-page-application fallback rule to `index.html`.

The wasm build enables iced's `fira-sans` feature so the canvas has a bundled fallback font; browser
wasm has no system font database to discover, and without a bundled font text does not paint even
though widget backgrounds do.

The hosting document references `bootstrap.js` through the configured `public_path` prefix
(`/bootstrap.js` by default), and the bootstrap script resolves the wasm module, wasm-bindgen glue,
and reload endpoint from absolute or module-relative URLs rather than document-relative paths. This
keeps nested client routes such as `/notes/5` working: relative `./bootstrap.js` would otherwise
resolve to `/notes/bootstrap.js` and leave the canvas blank.

Automated browser smoke coverage lives in `scripts/browser-smoke.py` and the
`browser_smoke` CLI integration test. When Chromium, chromedriver, wasm-bindgen, and Python are
available, the test builds the generated web starter, loads it in headless Chromium, and verifies
the iced WebGL2 canvas starts. Missing browser tooling causes the test to skip with an explicit
message.

## Platform I/O

The web target supplies the iced canvas host, browser history driver, and delivery pipeline. It
ships no storage, HTTP, clipboard, or timer providers (D62). Applications use browser crates such as
`gloo` and `web-sys` directly, or wrap them in their own platform module when sharing code with
native. Browser runtime permissions, such as clipboard access, are handled by the application as
ordinary messages; the target itself makes no capability promises beyond the canvas host.

## Configuration

`[target.web]` owns web-only options such as development port, public path for built assets, and the
document title used by the hosting shell. Build profile, route source, and shared asset declarations
are not repeated there. The web target deserializes its own configuration table, applies defaults,
rejects unknown keys, and validates values such as the development port before hooks or Cargo start.

## Deliberately absent

- Renderer selection or multiple web presentation backends.
- A browser-native control layer; UI and input are owned by iced.
- Server-side rendering and hydration.
- A production application server. The output is static files; server APIs belong to the application
  or its deployment.

These are boundaries of this target, not claims that other delivery models could never be added.
Adding one would be a new target or an explicit build option, not an implicit fallback behind the
existing web target.
