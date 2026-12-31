# Sundae design

> Status: early implementation · Design settled 2026-12-27 → 2026-12-29 · Milestones 1–3 implemented; milestone 4 core, asset declarations/manifest pipeline, hook/build library, target toolbox, native/web targets with dev supervision and browser history backend, generated `App` runtime/view/outlet glue and Driver integration from `routes!` shared/domain headers, native iced window hosting with a runnable starter UI, wasm-bindgen glue staging, browser iced WebGL hosting, owner subscriptions/full init effects, versioned external target process protocol v3, cross-platform process-tree cleanup, real-browser-verified WebGL hosting, and runnable native/web CLI starters implemented; `sundae-kit` and platform capability providers removed (D61, D62)

Sundae is a metaframework for [iced](https://github.com/iced-rs/iced): typed pages and layouts, an
explicit route tree, app-owned shared state, logical assets, build hooks, and delivery targets for
native and web.

The core is an Elm application: one owner per piece of state, messages that describe what happened,
and effects represented as tasks rather than hidden mutation. Sundae keeps that model across pages,
persistent layouts, and application-wide state.

## Design map

| Document | What it owns |
|---|---|
| [Vision](vision.md) | Problem, goals, non-goals, and principles |
| [Architecture](architecture.md) | Layers, dependency rules, and the shape of an application |
| [Runtime](runtime.md) | Messages, commands, tasks, subscriptions, and effect ordering |
| [State](state.md) | Ownership, app-wide shared state, layout state, and platform I/O |
| [Routing](routing.md) | The module-based route table, matchit matching, history, and navigation |
| [Layouts](layouts.md) | Persistent layout instances, outlets, extractors, guards, and preservation |
| [Pages](pages.md) | The page contract and page lifecycle |
| [Assets](assets.md) | `asset!`, embed vs URL strategies, hashing, and dev/release behavior |
| [Hooks](hooks.md) | `sundae.toml` hooks, watching, and build ordering |
| [Diagnostics](diagnostics.md) | Build-time validation and readable failures |
| [Crates](crates.md) | Crate boundaries, names, and dependency direction |
| [Delivery targets](delivery/targets.md) | The target API, toolbox, and third-party targets |
| [Native target](delivery/native.md) | Embedded desktop delivery |
| [Web target](delivery/web.md) | wasm delivery, canvas rendering, and the dev server |
| [Decisions](decisions.md) | Settled calls and where their rationale lives |
| [Hot reload](hot-reload.md) | Future target-independent hot-reload principle (not CLI or target-contract logic) |
| [Open questions](open-questions.md) | Unresolved choices and prototype risks, grouped by area |
| [Policy](policy.md) | iced pinning, Rust support, license, and contribution policy |
| [Roadmap](roadmap.md) | Suggested implementation order |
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
iced widgets, runtime, and target driver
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
- **Target** — the part that owns delivery: compilation profile, asset strategy, artifacts, dev
  server, and run command.
- **Driver** — the target-provided implementation of history, links, and external navigation.
