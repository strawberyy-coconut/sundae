# Sundae design

> Status: early implementation · Reworked 2026-12-31: `sundae` is the routing and state library
> for iced, and lean platform drivers host apps and provide platform history while consuming only
> the public facade (D69). Assets are removed from the library and drivers (D70); `HostedApp` is
> the asset-free host contract that stays in the library (D71). Bundling and the CLI are removed
> (D80). Terminology settled in D72: platform crates are **drivers** and the navigation boundary
> inside the library is **`History`**. Earlier milestone notes that referenced `sundae-kit`,
> capability providers, assets, hooks, a dev server, or a bundle CLI are superseded.

Sundae is an Elm-style routing and state library for [iced](https://github.com/iced-rs/iced): typed
pages and layouts, an explicit route tree, app-owned shared state, commands, extractors, guards,
and a history `History` boundary. Downstream platform drivers provide native and web hosting,
platform history implementations, and (in the future) persistent state storage.

The core is an Elm application: one owner per piece of state, messages that describe what happened,
and effects represented as tasks rather than hidden mutation. Sundae keeps that model across pages,
persistent layouts, and application-wide state.

## Design map

| Document | What it owns |
|---|---|
| [Vision](vision.md) | Problem, goals, non-goals, and principles |
| [Architecture](architecture.md) | Library layer, platform drivers, and the shape of an application |
| [Runtime](runtime.md) | Messages, commands, tasks, subscriptions, and effect ordering |
| [State](state.md) | Ownership, app-wide shared state, layout state, and platform I/O |
| [Routing](routing.md) | The module-based route table, matchit matching, history, and navigation |
| [Layouts](layouts.md) | Persistent layout instances, outlets, extractors, guards, and preservation |
| [Pages](pages.md) | The page contract and page lifecycle |
| [Diagnostics](diagnostics.md) | Build-time validation and readable failures |
| [Crates](crates.md) | Crate boundaries, names, and dependency direction |
| [Drivers](delivery/drivers.md) | The lean downstream driver boundary |
| [Native driver](delivery/native.md) | Native host and history |
| [Web driver](delivery/web.md) | wasm host and browser history |
| [Decisions](decisions.md) | Settled calls and where their rationale lives |
| [Hot reload](hot-reload.md) | Future driver-independent hot-reload principle (not driver logic) |
| [Open questions](open-questions.md) | Unresolved choices and prototype risks, grouped by area |
| [Policy](policy.md) | iced pinning, Rust support, license, and contribution policy |
| [Roadmap](roadmap.md) | Current state and suggested next work |
| [References](references.md) | Upstream projects and prior art |

## The application in one view

```text
routes! table
  └─ path scopes, layout blocks, and page entries
        │
        ▼
generated route tree, matchit registration, messages, and extractor glue
        │
App
  ├─ root state scope: one State/Message/update/subscriptions owner
  ├─ active layout instances with their own state
  └─ active page
        │
        ▼
iced widgets and runtime
        │
        ▼
host loop (application-owned, or supplied by a downstream driver)
```
