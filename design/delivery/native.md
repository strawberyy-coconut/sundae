# Native target

The native target produces a host executable that runs the same iced application the rest of Sundae
builds. It is the simplest delivery path: no network server, no separate asset directory, and no
cross-compilation toolchain unless the application chooses one.

## Build and assets

- Cargo builds the application binary for the host target.
- The asset strategy is **Embed**. `asset!` values resolve to bytes and metadata in the executable.
- Image, SVG, and font data needed by the kit are loaded from embedded handles.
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

`sundae_vanilla_target::run_app::<App>()` is the standard native host. It creates `NativeDriver` and the
target capabilities, runs the generated app through `HostedApp`, flushes pending history actions, and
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
Persistent state must go through a storage capability. Asset-only changes that are embedded still
require rebuilding the binary because the bytes live inside it; unhashed development URL behavior is
a web concern.

Child process cleanup follows the same rule as hooks: the CLI owns the process tree (a POSIX process
group on Unix, a Job Object on Windows) and does not leave a stale application or background child
running after a failed build, rebuild, or exit.

### Native HTTP TLS and trusted roots

Native HTTP uses `ureq` with rustls (`aws-lc-rs` provider) and trusts the bundled Mozilla/webpki root
store by default. Applications that need a private or self-signed CA can supply trusted roots
explicitly:

```rust
let root_pem = std::fs::read("private-ca.pem")?;
let capabilities =
    sundae_vanilla_target::capabilities_with_trusted_root_pem(&root_pem)?;
```

Or configure an environment directly with `NativeHttp::with_trusted_root_pem(pem)`,
`NativeHttp::with_trusted_root_der(der)`, `NativeHttp::with_tls_config(config)`, or
`NativeEnvironment::with_trusted_root_pem(pem)`. Explicit roots replace the bundled webpki store;
to trust both public and private roots, pass a combined PEM bundle (or build a custom
`ureq::tls::TlsConfig` with `NativeHttp::with_tls_config`).

## Capabilities

Native capabilities include window management, keyboard and pointer input, IME and clipboard where
the platform integration supports them, and file selection or drop where implemented. A kit widget
requiring a capability the native target does not provide fails at compile time at that widget, not
at the moment the user interacts with it.

Accessibility is whatever iced and the platform windowing integration provide. Sundae does not
promise a platform accessibility tree beyond that stack.

The native clipboard provider keeps its platform clipboard handle on a dedicated worker thread so
X11/Wayland selection ownership survives between capability calls. Display-dependent tests are
gated on `DISPLAY`/`WAYLAND_DISPLAY`: the OS clipboard round-trip test and the generated native
starter window liveness/title check run under Xvfb or a real session and skip cleanly without a
display.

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
