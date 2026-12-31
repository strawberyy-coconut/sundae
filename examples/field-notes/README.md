# Field Notes example

A small, runnable Sundae app used to explain the framework end to end. It is a
standalone Cargo project (`[workspace]` in `Cargo.toml`) that depends on the
workspace crates by path.

## What it shows

| File | Role |
|---|---|
| `src/main.rs` | Thin platform entrypoints: native `run_app` with `WindowConfig` and wasm `run_app` |
| `src/lib.rs` | Shared app crate: exposes `assets` and `routes` |
| `src/assets.rs` | Logical asset declaration `asset!("/assets/logo.png")` |
| `src/routes/mod.rs` | `Shared`, module declarations, and the `routes!` table |
| `src/routes/domains/notebook.rs` | Shared domain state, updates, and `View` extractor |
| `src/routes/layouts/shell.rs` | Persistent layout with navigation buttons |
| `src/routes/pages/` | overview (`/`, shows the logo), library (`/notes`), reader (`/notes/{id}`), about (`/about`) |
| `assets/logo.png` | Asset resolved from cwd on native and from `/assets/logo.png` on web |

Inside `src/routes/`:

- `Shared` holds the single shared domain state, `notebook`.
- `domains::notebook` owns entries and notices and exposes a read-only
  `notebook::View` extractor.
- `layouts::shell::Shell` is the persistent layout with navigation buttons.
- `sundae::routes!` generates `Route`, `App`, `AppMessage`, message wrappers,
  subscription plumbing, and the `HostedApp` implementation.
- The overview page takes `assets: Assets<'_>` and renders
  `sundae::image(&assets, &crate::assets::LOGO)` — the same code on native and web.
- Views are ordinary iced widgets from `sundae::widget`.

## Run

From the repository root:

```sh
# Native desktop window (run from the app directory so assets resolve from cwd)
(cd examples/field-notes && cargo run)

# Native route check without a window
cargo run --manifest-path examples/field-notes/Cargo.toml -- --headless /notes/2

# Native under a virtual display
xvfb-run -a -s "-screen 0 1024x768x24" \
  cargo run --manifest-path examples/field-notes/Cargo.toml

# Native bundle: dist/vanilla/field-notes + dist/vanilla/assets/logo.png
cargo run -p sundae-cli --bin sundae -- bundle --target vanilla \
  --manifest-path examples/field-notes/Cargo.toml
(cd examples/field-notes/dist/vanilla && ./field-notes)

# Web bundle: dist/web contains index.html, bootstrap.js, wasm glue, and assets/
cargo run -p sundae-cli --bin sundae -- bundle --target web \
  --manifest-path examples/field-notes/Cargo.toml

# Serve the web bundle with any static file server, for example:
python3 -m http.server 8080 --directory examples/field-notes/dist/web
```
