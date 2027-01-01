# Field Notes — native validation app

Field Notes is the **native-only** validation app for the `sundae-vanilla-driver`. It is a small
notebook whose route tree, shared state, layout, pages, form validation, and sidecar asset exercise
the library and native host end to end.

| Path | Role |
|---|---|
| `app/` | `field-notes-app`: the application model. Depends only on `sundae`. |
| `native/` | `field-notes-native`: the launcher. Depends on `field-notes-app` and `sundae-vanilla-driver`. |
| `app/assets/welcome.txt` | App-owned sidecar file read at runtime (not embedded). |
| `app/assets/NoteSans.ttf` | App-supplied font (Cantarell, SIL OFL in `Cantarell-OFL.txt`) registered through `WindowConfig::with_font` and selected with `with_default_font`. |

## What this app validates

- **Native driver:** `run_app::<App>(WindowConfig)`, `NativeHistory`, `--headless` route checks, and
  `WindowConfig::with_font` / `with_default_font` loading an app-owned font.
- **App-owned assets (D70, D84):** `app/src/assets.rs` resolves `welcome.txt` with an authoritative
  `FIELD_NOTES_ASSETS` override, then `<exe dir>/assets/welcome.txt`, then the crate's `assets/`
  directory in debug builds only. The overview page shows which path was read, or the error if the
  file is missing.
- **Form validation in page state:** `/notes` rejects empty titles and titles over 60 characters
  before anything reaches root shared state.
- **Stale page-task results:** the overview page starts a page-owned 1.5 s task on a dedicated
  thread with a `futures::oneshot` result, so the executor thread is never blocked. Navigating away
  before it finishes unmounts the page instance and the late result is discarded.
- **No private API:** the app and launcher never import `sundae::__private`.

## Routes

| Path | Page |
|---|---|
| `/` | Overview: sidecar asset, shared notebook summary, slow-check task |
| `/notes` | Note list, validated add form, pin/delete actions |
| `/notes/{id}` | Note detail with `Path<u64>` capture and pin/delete |
| `/about` | Static page |

## Run

From the repository root:

```sh
# Native window
cargo run -p field-notes-native

# Headless route check (no window)
cargo run -p field-notes-native -- --headless /notes/2
# prints: resolved /notes/2
```

### Running from a copied folder (sidecar asset)

The driver does not copy assets. During `cargo run`, the overview page falls back to the asset file
inside the crate. To run a copied executable with its sidecar file:

```sh
cargo build -p field-notes-native
mkdir -p dist/assets
cp target/debug/field-notes-native dist/
cp examples/field-notes/app/assets/welcome.txt dist/assets/
(cd dist && ./field-notes-native)
```

Or point `FIELD_NOTES_ASSETS=/path/to/assets` at the directory. When the variable is set it is the
only directory searched, so `FIELD_NOTES_ASSETS=/tmp/missing` proves the missing-file error path
even while the crate's own `assets/` directory exists. Release builds never read the crate's source
`assets/` directory.

## Manual validation checklist

1. Start on `/` and confirm the "Sidecar asset" and "Loaded from" lines show the expected path.
2. Click "Start 1.5s slow check", immediately navigate to About, wait, return to Overview: no result
   appears and the page starts fresh.
3. Run the slow check without leaving: the result appears after 1.5 s.
4. On `/notes`, submit an empty title and a 70-character title: both show a validation error and no
   entry is added. A valid title is added to shared state and the shell counter updates.
5. Open `/notes/2`, pin and delete it; use the shell buttons and `--headless /notes/2` to check
   captures and route resolution.
6. Run from a copied `dist/` folder with and without `dist/assets/welcome.txt` to see the sidecar
   lookup and its error message.

See [`FINDINGS.md`](FINDINGS.md) for what this app revealed.
