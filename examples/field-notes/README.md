# Field Notes example

A small, runnable Sundae app used to explain the framework end to end. It is a
standalone Cargo workspace (`[workspace]` in `Cargo.toml`) that depends on the
workspace crates by path, split so the shared app model never names a delivery
driver.

## Layout

| Path | Role |
|---|---|
| `app/` | Shared app crate (`field-notes-app`), depends only on the `sundae` library facade |
| `app/src/routes/mod.rs` | Module declarations and the `routes!` table |
| `app/src/routes/state.rs` | Root shared-state scope composing app state and policy |
| `app/src/routes/domains/notebook.rs` | Ordinary notebook reducer state, updates, and `View` extractor |
| `app/src/routes/layouts/shell.rs` | Persistent layout with navigation buttons |
| `app/src/routes/pages/` | overview (`/`), library (`/notes`), reader (`/notes/{id}`), about (`/about`) |
| `native/` | Native launcher (`field-notes-native`): `sundae-vanilla-driver::run_app` with `WindowConfig` |
| `web/` | Web launcher (`field-notes-web`): `sundae-web-driver::run_app` on the wasm canvas |
| `iced/` | Custom iced launcher (`field-notes-iced`): owns the iced app loop and a hand-written `History` implementation, with no delivery crate |

Inside `app/src/routes/`:

- `routes::state` is the root state scope; its `State` holds the notebook reducer state and its `Message` coordinates app-wide updates.
- `domains::notebook` owns entries and notices and exposes a read-only
  `notebook::View` extractor.
- `layouts::shell::Shell` is the persistent layout with navigation buttons.
- `sundae::routes!` generates `Route`, `Cmd`, `App`, `AppMessage`, message wrappers,
  subscription plumbing, and the `HostedApp` implementation.
- Views are ordinary iced widgets from `sundae::widget`.
- Static files are the application's responsibility; this example has none, and
  the bundles copy no `assets/` directory.

The same `field-notes-app` crate is consumed unchanged by all three launchers.
They differ only in how the app is launched: `native` and `web` use the
downstream driver crates, while `iced` is a custom driver that owns the iced
loop and history itself. The driver crates live downstream of the `sundae`
library; each launcher's `src/main.rs` only names the generated `App` (plus the
host loop for `iced`).

## Run

From the repository root:

```sh
# Custom iced launcher (no delivery crate; hand-written host and history)
cargo run --manifest-path examples/field-notes/iced/Cargo.toml

# Native desktop window
cargo run --manifest-path examples/field-notes/native/Cargo.toml

# Native route check without a window
cargo run --manifest-path examples/field-notes/native/Cargo.toml -- --headless /notes/2

# Native under a virtual display
xvfb-run -a -s "-screen 0 1024x768x24" \
  cargo run --manifest-path examples/field-notes/native/Cargo.toml

# Native bundle: native/dist/vanilla/field-notes-native
cargo run -p sundae-cli --bin sundae -- bundle --driver vanilla \
  --manifest-path examples/field-notes/native/Cargo.toml
(cd examples/field-notes/native/dist/vanilla && ./field-notes-native)

# Web bundle: web/dist/web contains index.html, bootstrap.js, and wasm glue
cargo run -p sundae-cli --bin sundae -- bundle --driver web \
  --manifest-path examples/field-notes/web/Cargo.toml

# Serve the web bundle with any static file server, for example:
python3 -m http.server 8080 --directory examples/field-notes/web/dist/web
```
