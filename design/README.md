# Sundae design

> Status: early implementation · Reworked 2026-12-31: `sundae` is the routing and state library
> for iced, and delivery targets plus the CLI are a downstream metaframework that consumes only the
> public facade (D69). Assets are removed from the library and metaframework (D70); `HostedApp` is
> the asset-free host contract that stays in the library (D71). Earlier milestone notes that
> referenced `sundae-kit`, capability providers, assets, hooks, or a dev server are superseded.

Sundae is an Elm-style routing and state library for [iced](https://github.com/iced-rs/iced): typed
pages and layouts, an explicit route tree, app-owned shared state, commands, extractors, guards,
and a history `Driver` boundary. A separate downstream metaframework hosts and bundles Sundae apps
for native and web.

The core is an Elm application: one owner per piece of state, messages that describe what happened,
and effects represented as tasks rather than hidden mutation. Sundae keeps that model across pages,
persistent layouts, and application-wide state.

## Design map

| Document | What it owns |
|---|---|
| [Vision](vision.md) | Problem, goals, non-goals, and principles |
| [Architecture](architecture.md) | Library layer, downstream metaframework, and the shape of an application |
| [Runtime](runtime.md) | Messages, commands, tasks, subscriptions, and effect ordering |
| [State](state.md) | Ownership, app-wide shared state, layout state, and platform I/O |
| [Routing](routing.md) | The module-based route table, matchit matching, history, and navigation |
| [Layouts](layouts.md) | Persistent layout instances, outlets, extractors, guards, and preservation |
| [Pages](pages.md) | The page contract and page lifecycle |
| [Diagnostics](diagnostics.md) | Build-time validation and readable failures |
| [Crates](crates.md) | Crate boundaries, names, and dependency direction |
| [Delivery targets](delivery/targets.md) | The downstream target contract and CLI |
| [Native target](delivery/native.md) | Native host and bundle target |
| [Web target](delivery/web.md) | wasm host and web bundle target |
| [Decisions](decisions.md) | Settled calls and where their rationale lives |
| [Hot reload](hot-reload.md) | Future target-independent hot-reload principle (not CLI or target-contract logic) |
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
  ├─ Shared: app-wide state domains
  ├─ active layout instances with their own state
  └─ active page
        │
        ▼
iced widgets and runtime
        │
        ▼
host loop (application-owned or supplied by a downstream target)
```

The route tree is also the layout tree and the state-ownership tree. A layout is an explicit block in
the route declaration, not something inferred from a directory or URL prefix; path scopes add URL
segments and captures without creating runtime instances.

## Vocabulary

- **Owner** — the object that owns a piece of state and is the only code allowed to mutate it. The
  owners are the app, layouts, and pages.
- **Shared state** — app-owned state with the lifetime of the whole application. It is shared in
  lifetime and access, not stored in a global singleton.
- **Scope** — a route-tree node that contributes a path prefix, typed captures, grouping, or policy.
  A scope alone has no runtime instance.
- **Layout** — a route-tree node with a persistent runtime instance. It may own state, wrap an
  outlet, expose a read-only view, and apply policy to its descendants.
- **Extractor** — a read-only input parameter requested by a guard, layout, or page function, such as
  a shared-state projection, a scoped layout handle, or a typed route value.
- **Page** — a leaf route with its own state and view.
- **Outlet** — the child element passed to a layout, containing nested layouts and eventually the
  active page.
- **Command** — the value returned by an update function. It can carry tasks, messages to ancestor
  layouts or shared domains, and at most one navigation intent.
- **Domain** — an independent Elm reducer inside app shared state, such as session, settings, or a
  user cache.
- **Driver** — the platform history boundary: an interface implemented by hosts (native window
  history, browser history, or a test stack). The library owns the trait and `MemoryDriver`; real
  platform drivers live in the downstream metaframework or application hosts.
- **HostedApp** — the library's asset-free contract for an app that a host loop can create, visit,
  update, and render. Generated `routes!` apps implement it; hosts drive it.
- **Target** — a downstream metaframework crate that owns delivery: compiling an application and
  producing a bundle folder. Targets never define routing or state semantics.
