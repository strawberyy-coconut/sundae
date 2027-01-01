# Ledger — custom-driver validation app

Ledger is the **custom-driver** validation app. It lives outside the built-in driver crates: the
custom driver crate is under `examples/ledger/driver`, depends only on the public `sundae` facade
and `iced`, and implements the full current driver surface (host loop, typed configuration, and a
platform `History`).

| Path | Role |
|---|---|
| `app/` | `ledger-app`: the application model. Depends only on `sundae` (plus `futures` for its app-owned ticker stream). |
| `driver/` | `ledger-driver`: the custom driver. Depends only on `sundae` and `iced`. Provides `Config`, `run_app`/`run`/`run_with_subscription`, re-exported `iced`, and `PersistentHistory`. |
| `launcher/` | `ledger-launcher` (binary `ledger`): wires the app and driver together. Depends on `ledger-app` and `ledger-driver`, not on `sundae` directly. |
| `app/assets/welcome.txt` | App-owned sidecar file read at runtime. |
| `app/assets/about.txt` | Embedded at compile time with `include_str!`. |
| `app/assets/LedgerSans.ttf` | App-supplied font (Cantarell, SIL OFL in `Cantarell-OFL.txt`) registered through the custom driver's `Config::with_font` / `with_default_font`. |

## What this app validates

- **Driver boundary:** a full third driver — host loop, typed `Config` builder (title, window size,
  fonts, persisted history file), `History` implementation, re-exported `iced` — built with zero
  `sundae::__private` imports in the app, driver, or launcher. All low-level helpers take `Config`.
- **Distinct `History` semantics:** `PersistentHistory` stores its stack and cursor in a small text
  file after every push/replace/back/forward and restores them on the next launch. Back/forward
  queue `HistoryEvent`s that the host folds back into the app. An explicit CLI location starts a
  fresh stack and overwrites the saved one.
- **Boot:** the custom host boots with `HostedApp::visit_and_flush`, which applies any initial guard
  redirect or init navigation as a history action; the earlier compare-and-replace workaround is
  gone (the library now records `HistoryAction::Replace` for guard-redirected visits).
- **Page-owned subscription:** the overview page subscribes to a one-second ticker stream built
  from an app-owned thread + `futures` channel; leaving the page drops the receiver and the thread
  exits. Returning resets the counter. iced's native `time` backend is unavailable with the current
  driver feature set, so the app owns the stream.
- **Assets:** sidecar text loaded with an authoritative `LEDGER_ASSETS` override, then
  `<exe dir>/assets/welcome.txt`, then the crate's `assets/` directory in debug builds only;
  `about.txt` is embedded with `include_str!`. The custom driver provides no asset API.
- **App features:** validated entry form (description + whole-unit amount converted to cents),
  typed `/entries/{id}` capture, pin-style reimbursed toggle, totals in the layout.

## Run

From the repository root:

```sh
# Compile and run the custom driver window
cargo run -p ledger-launcher

# Headless check: resolves the route and writes the persisted history file
cargo run -p ledger-launcher -- --headless /entries/2
# prints:
#   resolved /entries/2
#   history cursor 1/1 entries

# Relaunch without a path: restores the saved location
cargo run -p ledger-launcher -- --headless
# prints: resolved /entries/2
```

The history file is `examples/ledger/launcher/ledger-history.txt` (gitignored). Passing an explicit
location overwrites the saved stack; launching with no arguments restores it.

## Manual validation checklist (windowed)

1. Start the app, navigate Overview → Entries → Entry #1 → About; press shell **Back** and
   **Forward** several times: the view follows the persisted history cursor.
2. Close the window and run `cargo run -p ledger-launcher` again: the app opens at the last
   location and Back/Forward still walk the saved stack.
3. On Overview, watch the subscription tick increment each second; go to Entries and return:
   the counter has reset and the old ticker thread exited.
4. On Entries, submit an empty description or a non-numeric amount: validation errors appear in the
   page and no entry is added. A valid entry appears in the list and updates the layout totals.
5. Open `/entries/2` via the CLI (`cargo run -p ledger-launcher -- /entries/2`): the entry renders
   from the typed capture.
6. Check the Overview sidecar path/line, and About's embedded text.

See [`FINDINGS.md`](FINDINGS.md) for what building a full custom driver revealed.
