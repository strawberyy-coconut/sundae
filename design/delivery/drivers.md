# Platform drivers

The library can be shared across platforms; hosting cannot. A native app runs in an iced window
over the native runtime; a web app runs as wasm over iced’s browser canvas path with browser
history. The library does not hide those differences.

A **driver** is a downstream crate that consumes only the public `sundae` API (D69, D72) and
provides a platform host plus implementations of library platform traits. Drivers are deliberately
lean: **hosting and `History` today, with persistent state storage as the only planned future
driver feature** (D80).

## What a driver owns

- Hosting: the iced window or wasm host loop, typed host configuration (`WindowConfig`, ...), and
  the platform launch helper (`run_app`).
- Platform history: an implementation of `sundae::History` (`NativeHistory`, `WebHistory` and its
  browser/memory backends).
- In the future, persistent state storage: one library-defined trait implemented by each platform
  driver. This is not implemented yet; no placeholder trait or storage dependency is added now.

A driver does not define pages, routes, guards, state, messages, or how views lay out iced widgets.
Those are owned by the library and iced.

## What a driver does not own

- Compiling or bundling applications. Cargo, `wasm-bindgen`, and application scripts own builds.
- A CLI, templates, config files, dev servers, watchers, reload endpoints, or process supervision.
- Asset pipelines or asset directory copying (D70).
- Platform capability providers for HTTP, clipboard, clocks, or dialogs (D62).
- Build-time hooks (ordinary `build.rs` belongs to applications, D66).

Applications own their static files and hosting documents. For web, the application owns its
`index.html`, bootstrap script, and wasm build/serve commands; the web driver only provides
`run_app`, `WebHistory`, and iced helpers.

## Configuration

Driver settings are typed Rust builders in application code, never a config file: `WindowConfig`
(native) and `WebConfig` (web) carry title/defaults, app-supplied fonts and default font selection
(D83). Every launch helper, including `run_app` and the low-level `run`/`run_with_subscription`
helpers, takes the driver's config type. There is no `sundae.toml`, bundle request, profile, or
output-directory option because drivers do not build anything.

## Built-in drivers

- **vanilla** — native host: `NativeHistory`, iced window hosting, `run_app::<App>(WindowConfig)`,
  and low-level iced helpers. See [Native](native.md).
- **web** — browser host: `WebHistory` over the browser History API, wasm iced WebGL hosting, and
  `run_app::<App>(WebConfig)`. See [Web](web.md).

Both are ordinary downstream crates using no private library entry points. Removing one from the
workspace does not require changes in the library.

## The split test

Adding a driver such as a native mobile host or an embedded host should require:

1. a new driver crate depending on `sundae`;
2. a host and platform `History` implementation for that platform;
3. typed configuration and tests.

It should require no change to the route tree, layout lifecycle, shared-state rules, view API, or
command ordering — and no new dependency from the library to the driver layer. If a new driver
needs a core change, the boundary is wrong.

## Deferred

- Persistent state storage trait and platform implementations (the only planned driver extension).
- Deployment, installers, bundling, remote deployment, and hosted previews.
- A reload/session protocol for development tooling; hot reload is a future driver-independent
  design ([Hot reload](../hot-reload.md)).
- Driver-provided configuration schemas, asset pipelines, or plugins that add routing/state
  semantics.
