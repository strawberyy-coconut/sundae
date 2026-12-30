# Field Notes example

A small, runnable Sundae app used to explain the framework end to end. It is a
standalone Cargo project (`[workspace]` in `Cargo.toml`) that depends on the
workspace crates by path.

## What it shows

| File | Role |
|---|---|
| `src/main.rs` | Thin platform entrypoints: native `run_app` and wasm-bindgen `run_app` |
| `src/routes/mod.rs` | `Shared`, module declarations, and the `routes!` table |
| `src/routes/domains/notebook.rs` | Shared domain state, persistence, and `View` extractor |
| `src/routes/layouts/shell.rs` | Persistent layout with navigation buttons |
| `src/routes/pages/` | `overview` (`/`), `library` (`/notes`), `reader` (`/notes/{id}`), `about` (`/about`) |
| `sundae.toml` | Native and web target configuration |
| `assets/` | Declared asset directory |

Inside `src/routes/`:

- `Shared` holds the single shared domain state, `notebook`.
- `domains::notebook` owns entries, persists them as JSON through the storage capability,
  and exposes a read-only `notebook::View` extractor.
- `layouts::shell::Shell` is the persistent layout with navigation buttons.
- Pages: `/` overview, `/notes` library (add/pin/delete), `/notes/{id}` reader
  (typed path capture + clipboard copy), `/about`.
- `sundae::routes!` generates `Route`, `App`, `AppMessage`, message wrappers,
  subscription plumbing, and the `HostedApp` implementation.

## Run

From the repository root:

```sh
# Native desktop window
cargo run --manifest-path examples/field-notes/Cargo.toml

# Native route check without a window
cargo run --manifest-path examples/field-notes/Cargo.toml -- --headless /notes/2

# Native under a virtual display, with isolated storage
SUNDAE_STORAGE_DIR=/tmp/field-notes \
  xvfb-run -a -s "-screen 0 1024x768x24" \
  cargo run --manifest-path examples/field-notes/Cargo.toml

# Web build (writes examples/field-notes/dist/web)
cargo run -p sundae-cli --bin sundae -- build --target web \
  --manifest-path examples/field-notes/Cargo.toml
```

Native storage defaults to `$SUNDAE_STORAGE_DIR`, or `.sundae-storage` in the
current directory when unset. The web host stores the same key in
`localStorage`.
