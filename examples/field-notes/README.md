# Field Notes example

A small, runnable Sundae app used to explain the framework end to end. Its
crates are members of the root Cargo workspace and depend on the workspace
crates by path, split so the shared app model never names a platform driver.

## Layout

| Path | Role |
|---|---|
| `app/` | Shared app crate (`field-notes-app`), depends only on the `sundae` library facade |
| `app/src/routes/mod.rs` | Module declarations and the `routes!` table |
| `app/src/routes/state.rs` | Root shared-state scope owning notebook state, updates, subscriptions, and `View` extractor |
| `app/src/routes/layouts/shell.rs` | Persistent layout with navigation buttons |
| `app/src/routes/pages/` | overview (`/`), library (`/notes`), reader (`/notes/{id}`), about (`/about`) |
| `native/` | Native launcher (`field-notes-native`): `sundae-vanilla-driver::run_app` with `WindowConfig` |
| `web/` | Web launcher (`field-notes-web`): `sundae-web-driver::run_app` on the wasm canvas, with app-owned hosting files in `web/site/` |
| `iced/` | Custom iced launcher (`field-notes-iced`): owns the iced app loop and a hand-written `History` implementation, with no driver crate |

Inside `app/src/routes/`:

- `routes::state` is the root state scope; it owns entries and notices, update
  policy, subscriptions, and the read-only `state::View` extractor used by pages
  and layouts.
- `layouts::shell::Shell` is the persistent layout with navigation buttons.
- `sundae::routes!` generates `Route`, `Cmd`, `App`, `AppMessage`, message wrappers,
  subscription plumbing, and the `HostedApp` implementation.
- Views are ordinary iced widgets from `sundae::widget`.
- Static files are the application's responsibility; this example has none.

The same `field-notes-app` crate is consumed unchanged by all three launchers.
They differ only in how the app is launched: `native` and `web` use the
downstream driver crates for hosting and history, while `iced` is a custom host
that owns the iced loop and history itself. The driver crates live downstream of
the `sundae` library; each launcher's `src/main.rs` only names the generated
`App` (plus the host loop for `iced`).

## Run

From the repository root:

```sh
# Custom iced launcher (no driver crate; hand-written host and history)
cargo run --manifest-path examples/field-notes/iced/Cargo.toml

# Native desktop window
cargo run --manifest-path examples/field-notes/native/Cargo.toml

# Native route check without a window
cargo run --manifest-path examples/field-notes/native/Cargo.toml -- --headless /notes/2

# Native under a virtual display
xvfb-run -a -s "-screen 0 1024x768x24" \
  cargo run --manifest-path examples/field-notes/native/Cargo.toml
```

The web launcher owns its wasm build and hosting document; see
[`web/README.md`](web/README.md) for the build and serve commands.
