# Delivery targets

> **Note (current implementation):** parts of this document are superseded by decisions D63–D68 in [Decisions](../decisions.md). The CLI is a target-agnostic bundle tool, `sundae-target` exposes only `Target::bundle`, targets produce a bundle folder with `assets/`, hooks are `build.rs`, assets are cwd/URL descriptors, and hot reload is a future target-independent design ([Hot reload](../hot-reload.md)).


The logical application can be shared across platforms; delivery cannot. A native build embeds bytes
in an executable and restarts it to reload. A web build emits wasm, glue, a page, and content-hashed
files, and reloads through a development server. A future static export writes files with no server.
The core must not pretend these are the same pipeline.

A **target** owns everything between “the application is ready to build” and “the user can run it.”

## What a target owns

- Cargo invocation: compilation target, features, profile, and rustflags.
- Asset strategy: embedded bytes, hashed URLs, or inline output.
- Artifact layout and final assembly.
- Development server or process supervisor, file watching, and reload transport.
- How hooks for the target are scheduled in the pipeline.
- Run and deployment-specific instructions where the target defines them.

A target does not define pages, routes, guards, state, messages, or how views lay out iced widgets.
Those are owned by the application model and iced.

## The trait

```rust
pub trait Target {
    fn name(&self) -> &'static str;
    fn asset_strategy(&self, profile: Profile) -> AssetStrategy;

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError>;
    fn dev(&self, ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError>;
    fn run(&self, artifacts: &Artifacts) -> Result<(), TargetError> {
        Ok(())
    }
}
```

`BuildCtx` and `DevCtx` provide the toolbox rather than a bag of globals:

- configuration for the application and this target;
- hook runner with the target name and profile;
- Cargo command builder carrying the target’s chosen flags and features;
- file watcher and debounce utilities;
- asset hasher, copier, and manifest writer;
- reload bus for development;
- output and diagnostic logging.

A target composes these pieces. Two targets may use the same watcher or asset copier with different
pipelines; sharing is library reuse, not inheritance from a base target.

`Artifacts` describes what was produced: the runnable command or served directory, emitted asset
manifest, and metadata the CLI needs to report or run the result. A target returns artifacts only
after a successful assembly. Failure does not leave a half-updated output directory presented as
current.

## Configuration

Configuration lives in `sundae.toml` under a target-specific table:

```toml
[target.web]
dev_port = 8080

[target.vanilla]
window_title = "Notes"
```

Common build settings such as profile and route source path are not repeated per target. The CLI
parses `[target.<name>]` as an opaque table and forwards it to the selected target. The target owns
its typed configuration, defaults, unknown-key rejection, and validation, normally by deserializing
the table with `serde`. Configuration may contain nested tables, arrays, and maps; the CLI does not
interpret target-specific keys, so a new target or a new configuration shape needs no CLI change.
The CLI-owned configuration remains `[app]`, hooks, target selection, output-directory defaults, and
the target metadata advertised by the target contract. Targets parse and validate their
configuration before hooks or Cargo start, so unknown keys and invalid values fail before build
work. An in-process validation callback may add checks that go beyond deserialization.

Hooks use the same target names to select which build commands apply. The target decides when its
applicable hooks run: before asset collection, before Cargo, or before final assembly. It passes the
target name, profile, and output paths to the hook environment as described in [Hooks](../hooks.md).

## Built-in targets

- **vanilla** — a host executable built with iced, embedded assets, direct process run, and
  restart-on-rebuild development. See [Native](native.md).
- **web** — wasm and glue assembled with a canvas-oriented iced driver, hashed assets in release,
  served assets in development, and reload through a dev server. See [Web](web.md).

Both are ordinary implementations of `Target`. They use no private entry points. Removing one from
the workspace should not require changes in the core.

## Third-party targets

Two composition modes support targets that do not live in the Sundae workspace.

### A target crate linked into a project runner

A target crate implements `Target` and is used by a project-local xtask or runner. The CLI’s
orchestration is exposed as a library, so the xtask links `sundae-target`, the target crate, and the
CLI library, registers the target, and reuses configuration, hook, and reporting behavior instead
of duplicating CLI logic. The runner gets the full typed toolbox and returns `Artifacts` directly.
This is appropriate when the target is developed alongside an application and does not need to ship
inside the `sundae` binary.

### An external target process

For a separately installed tool, the CLI searches for an executable named `sundae-target-<name>` on
`PATH` (or configured registry search paths) and speaks versioned JSON-lines protocol v3 over
stdin/stdout, one object per line:

- `handshake` request `{ "type": "handshake", "protocol": 3, "client": "..." }`; the target replies
  with `{ "type": "handshake", "protocol": 3, "target": "<name>", "compile_target": ..., "asset_strategy": { "debug": ..., "release": ... } }`. If the protocol is unsupported the target replies with a structured `error` frame.
- `build` and `dev` requests carry the wire `BuildRequest` (`target`, `profile`, `app_root`,
  `output_dir`, `manifest_path`, `compile_target`, `host_triple`) and `config`, the raw
  `[target.<name>]` table as a JSON object (`{}` when absent, including nested tables and arrays).
- The target validates and deserializes `config` itself before doing hooks or Cargo work, and
  reports configuration failures as structured `error` frames. The CLI only validates the request
  name and compile target from the handshake declaration.
- The target may stream `log` frames (`level`: `info`/`warn`/`error`, `message`) before its terminal
  response.
- A build ends with an `artifacts` frame carrying `target`, `profile`, `runnable`,
  `served_directory`, optional asset manifest, outputs, and metadata.
- A dev request ends with a `dev` frame carrying an optional URL and runnable command; the process
  remains alive until the CLI sends `{ "type": "stop" }` or closes stdin, and the CLI stops the child
  on session cleanup.
- Any failure returns `{ "type": "error", "error": { "code": "...", "message": "...", "help": "..." } }` and the target exits.

Stdout is reserved for protocol frames; human diagnostics belong in log frames or stderr. The
handshake carries only metadata the CLI consumes (target name, compile target, and asset
strategies); target-specific configuration is never interpreted by the CLI.

The protocol must not require the external target to depend on Sundae’s Rust crates. It is a process
contract for tools written in any language. It carries paths, commands, and artifact descriptions,
not Rust type names or closures.

The target still decides where hooks run and what environment they receive, but the CLI performs
the hook execution through `sundae-build` on its behalf. Reload events are sent through the CLI’s
reload bus; an external target does not open its own browser connection without declaring it.

## Validation and target metadata

A target declares the platforms it supports through `compile_target` and its Cargo features. The CLI
resolves the build request against that description before starting Cargo, so an impossible
combination fails with a target and option name instead of a platform import error. First-party
targets keep the same constraints in their Cargo features and add `compile_error!` guards for direct
Cargo builds, as described in [Diagnostics](../diagnostics.md).

Targets do not advertise platform capabilities (D62). Storage, HTTP, clipboard, and time belong to
the application and its platform crates; target metadata is limited to the delivery facts the CLI
consumes: name, compile target, and asset strategies.

## The split test

Adding a target such as a headless exporter or an embedded image builder should require:

1. a new target crate implementing `Target`;
2. a driver or platform binding for that target;
3. target configuration and tests.

It should require no change to the route tree, layout lifecycle, shared-state rules, view API, or
command ordering. If a new target needs a core change, the boundary is wrong.

## Deferred

- Protocol evolution beyond v3 (reload streaming and richer structured events).
- The public API shape of the CLI orchestration library used by project-linked runners.
- Deployment commands beyond local run; `run` is only a convenience for targets that have a local
  result. Installers, remote deployment, and hosted previews wait until local delivery is solid.
- Target-provided configuration UI or generated schema files. Targets may add optional
  introspection later; configuration validation remains target-owned.
- Plugins that add routing or state semantics. Targets deliver applications; they do not extend the
  application model.
