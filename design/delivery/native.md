# Native target

> **Note (current implementation):** parts of this document are superseded by decisions D63–D68 in [Decisions](../decisions.md). The CLI is a target-agnostic bundle tool, `sundae-target` exposes only `Target::bundle`, targets produce a bundle folder with `assets/`, hooks are `build.rs`, assets are cwd/URL descriptors, and hot reload is a future target-independent design ([Hot reload](../hot-reload.md)).


The native target produces a host executable that runs the same iced application the rest of Sundae
builds. It is the simplest delivery path: no network server, no separate asset directory, and no
cross-compilation toolchain unless the application chooses one.

## Build and assets

- Cargo builds the application binary for the host target.
- The asset strategy is **Embed**. `asset!` values resolve to bytes and metadata in the executable.
- Image, SVG, and font data referenced by views are loaded from embedded handles.
- The final artifact is the executable. Copying it elsewhere keeps assets working.
- No hashing or distribution directory is required because there are no external asset names to
  cache. A content hash may still exist in the descriptor for diagnostics and change detection.

Hooks that generate assets run before Cargo compilation so the generated files can be embedded.
Hooks that generate Rust run through the build-script path. If no hooks or generated code are used,
plain `cargo run` continues to work without the CLI.

## Driver and startup

The target supplies the native iced runtime and windowing setup. Navigation uses the in-memory
`Driver`:

- the initial location comes from the configured start route, or an optional deep link;
- `push`, `replace`, and `back`/`forward` update an in-memory history stack and cursor;
- external navigation events, when a platform integration provides them, enter the same history
  event path as browser history changes.

A native application has no address bar, so its in-memory history is not visible outside the process.
Desktop integrations may register a custom URL scheme or accept a path on launch; parsing that input
ends at the same route resolver and guards as any other navigation.

`sundae_vanilla_target::run_app::<App>()` is the standard native host. It creates `NativeDriver`, runs
the generated app through `HostedApp`, flushes pending history actions, and
folds `NativeDriver` events back into the app after each turn. Generated `src/main.rs` files only call
this function; the host loop is not part of user code. Passing `--headless` (or setting
`SUNDAE_HEADLESS`) resolves the initial location through the same app without opening a window and
prints `resolved <location>` for CI checks.

## Development

`sundae dev` for native:

1. runs applicable hooks;
2. builds the host binary;
3. starts it;
4. watches Rust and declared hook inputs;
5. stops the old process and starts the rebuilt one when a relevant file changes.

Restarting resets in-memory application state, which is the honest behavior for a rebuilt binary.
Persistent state requires the application's own storage code (D62). Asset-only changes that are embedded still
require rebuilding the binary because the bytes live inside it; unhashed development URL behavior is
a web concern.

Child process cleanup follows the same rule as hooks: the CLI owns the process tree (a POSIX process
group on Unix, a Job Object on Windows) and does not leave a stale application or background child
running after a failed build, rebuild, or exit.

## Platform I/O

The native target supplies the iced runtime, windowing, and history driver. It ships no storage,
HTTP, TLS, clipboard, or clock providers (D62). Applications that need them depend on the crates
they prefer (`ureq` or `reqwest` with the TLS stack they choose, `arboard`, `std::time`, and so on),
wrapping target differences themselves when the same domain must also run on the web.

Accessibility is whatever iced and the platform windowing integration provide. Sundae does not
promise a platform accessibility tree beyond that stack.

The generated native starter's window liveness/title check is display-gated on
`DISPLAY`/`WAYLAND_DISPLAY` and skips cleanly without a display.

## Configuration and outputs

Native configuration covers window title and initial size, start route, optional deep-link input,
and development run behavior. The exact keys are target-owned: the native target deserializes its
`[target.vanilla]` table, applies defaults, and rejects unknown keys before hooks or Cargo start.

The target produces the executable path and a record of embedded asset inputs. It does not claim a
web-style distribution directory or dev server.

## Deferred

- Installers, code signing, and app bundles.
- Hot reload that preserves process state. Restart-on-rebuild is the supported model.
- Mobile and embedded-native targets. They can reuse the target toolbox but have different windowing
  and asset constraints.
