# Library example: Reading List

A Sundae route tree hosted by an ordinary iced application. This example shows
what using `sundae` as a routing and state **library** for iced looks like
without the downstream metaframework: there is no delivery target, no CLI, no
bundler, and no asset pipeline in its dependency graph.

## What it shows

| File | Role |
|---|---|
| `src/main.rs` | Plain iced host: owns the app loop and drives the generated `App` through `HostedApp` |
| `src/history.rs` | Hand-written `Driver` implementation over an in-process history stack |
| `src/routes/mod.rs` | `Shared`, module declarations, and the `routes!` table |
| `src/routes/domains/tasks.rs` | Shared task-list domain and its read-only `View` extractor |
| `src/routes/layouts/shell.rs` | Persistent layout with navigation buttons |
| `src/routes/pages/` | home (`/`), list (`/tasks`), detail (`/tasks/{id}`) |

`routes!` generates `Route`, `App`, `AppMessage`, message wrappers,
subscription plumbing, and the `HostedApp` implementation; the host in
`main.rs` is the only place that knows iced.

## Run

```sh
cargo run --manifest-path examples/library/Cargo.toml
```

To verify that the library boundary holds:

```sh
cargo tree --manifest-path examples/library/Cargo.toml --depth 1
```

must list only `sundae` and `iced`, never `sundae-vanilla-target`,
`sundae-web-target`, `sundae-target`, or `sundae-cli`.
