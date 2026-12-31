# Delivery targets

The library can be shared across platforms; delivery cannot. A native build compiles a host
executable; a web build compiles wasm and assembles a static folder with a hosting document and
wasm-bindgen glue. The library must not pretend these are the same pipeline.

A **target** is a downstream metaframework crate that owns everything between “the application is
ready to build” and “the output folder exists.” Targets consume only the public `sundae` API (D69).

## What a target owns

- Cargo invocation: compilation target, package/binary selection, features, and profile.
- Hosting: the iced window or wasm host loop, platform history driver (`NativeDriver`,
  `WebDriver`), `run_app`, and typed host configuration builders.
- Artifact layout and final assembly: executable copy or static bundle staging.
- Logging through the `Logger` passed to `bundle`.

A target does not define pages, routes, guards, state, messages, or how views lay out iced widgets.
Those are owned by the library and iced. Targets copy no asset directory and ship no platform
capability providers (D62, D70).

## The trait

```rust
pub trait Target: Send + Sync {
    fn name(&self) -> &'static str;
    fn compile_target(&self) -> CompileTargetRequirement { CompileTargetRequirement::Host }
    fn validate(&self, _request: &BundleRequest) -> Result<(), TargetError> { Ok(()) }
    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, TargetError>;
}
```

- `name` is the stable target name (`vanilla`, `web`).
- `compile_target` is either the host or one exact triple (`wasm32-unknown-unknown`); the CLI
  validates the request against it before calling `validate` or `bundle`.
- `validate` fails early (for example a missing manifest) before Cargo runs.
- `bundle` compiles and assembles, returning `BundleArtifacts` (`target`, `profile`, `output_dir`,
  `outputs`, `metadata`) or a `TargetError` with an optional help line.

`BundleRequest` carries `target`, `profile`, `app_root`, `output_dir`, `manifest_path`,
`compile_target`, and `host_triple`. `Logger` receives `info`/`warn`; tests can use `CaptureLogger`.

## Configuration

Target settings are typed Rust builders in application code, never a config file (D65):

- `WindowConfig` for the native host;
- `WebBuild` and `WebTarget` fields for the web target (`title`, `public_path`, `package`, `binary`,
  `features`, `no_default_features`, `wasm_bindgen_program`, `output_dir`, `profile`);
- `NativeTarget` fields for the native bundle (`package`, `binary`, `features`,
  `no_default_features`).

There is no `sundae.toml`, no `[target.<name>]` table, and no hook configuration. Build-time
generation belongs in ordinary `build.rs` scripts (D66).

## CLI

`sundae-cli` is both a library and the thin `sundae` binary:

- `TargetRegistry` registers boxed `Target` implementations by name.
- `execute(args, &registry)` parses `bundle [--target <name>] [--release] [--manifest-path
  <Cargo.toml>] [--output-dir <dir>]`, `targets`, `--help`, and `--version`, validates compile
  targets, runs the selected target, and returns an `Execution` value.
- `run_and_print(&registry)` is the binary entry point; `src/main.rs` only registers the built-in
  targets.

The generic CLI library never imports or names a concrete target. It has no templates, dev server,
watcher, reload, session/process management, hooks, or external target protocol (D63, D64).

## Built-in targets

- **vanilla** — native host and bundle target: `NativeDriver`, iced window hosting,
  `run_app::<App>(WindowConfig)`, and `bundle()` writing the executable into the output folder. See
  [Native](native.md).
- **web** — browser host and bundle target: `WebDriver` over the browser History API, wasm iced
  WebGL hosting, `run_app::<App>()`, and `WebBuild` producing a static bundle folder with
  `index.html`, `bootstrap.js`, and wasm/wasm-bindgen glue. See [Web](web.md).

Both are ordinary implementations of `Target` and use no private library entry points. Removing one
from the workspace does not require changes in the library.

## Third-party targets

A downstream target crate implements `Target` and is registered in one of two ways:

- **Linked target**: a project-local xtask or custom binary depends on `sundae-cli` as a library,
  registers its target alongside any built-ins, and calls `execute`/`run_and_print`.
- **Replacement CLI**: a third-party binary registers its own set of targets and reuses the same
  `TargetRegistry`/`execute` library.

There is no external process protocol in v1 (D64). A target written in another language would need
a small Rust shim that invokes it via `Target::bundle`.

## The split test

Adding a target such as a headless exporter or an embedded image builder should require:

1. a new target crate implementing `Target` and depending on `sundae`;
2. a host or driver for that target;
3. typed configuration and tests.

It should require no change to the route tree, layout lifecycle, shared-state rules, view API, or
command ordering — and no new dependency from the library to the metaframework. If a new target
needs a core change, the boundary is wrong.

## Deferred

- Deployment commands, installers, remote deployment, and hosted previews.
- A reload/session protocol for development tooling; hot reload is a future target-independent
  design ([Hot reload](../hot-reload.md)).
- Any external-target process protocol or CLI dev loop.
- Target-provided configuration UI or generated schema files.
- Plugins that add routing or state semantics. Targets deliver applications; they do not extend the
  application model.
