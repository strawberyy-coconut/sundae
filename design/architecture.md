# Architecture

Sundae has two layers: a library for iced that supplies the application structure — routes, layouts,
state composition, commands, and the host seam — and a small downstream layer of platform drivers
that supplies native and web hosting plus platform history. iced supplies layout, widgets, events,
and rendering.

## Layering

```text
                              application
                      routes! / pages / layouts / state
                                    │
                                    ▼
        ┌─────────────────────────────────────────────────────┐
        │  sundae (library for iced)                          │
        │                                                     │
        │  sundae (facade) ──► sundae-core (runtime)          │
        │        │                   │                        │
        │        ├──► sundae-macros (routes!)                 │
        │        └──► sundae-routing (path rules, matchit)    │
        │                                                     │
        │  History + MemoryHistory, HostedApp, View/Element   │
        └─────────────────────────────────────────────────────┘
                                    ▲
                                    │ public `sundae` API only
        ┌─────────────────────────────────────────────────────┐
        │  downstream platform drivers                        │
        │                                                     │
        │  sundae-vanilla-driver (native host + history)      │
        │  sundae-web-driver (web host + browser history)     │
        └─────────────────────────────────────────────────────┘
                                    │
                                    ▼
                    iced widgets / renderers / hosts
```

The application's Rust code depends on the facade (`sundae`) and, when it wants a ready-made host,
on a driver crate. The library does not choose a renderer or a host. Building and serving are
ordinary Cargo/application concerns; Sundae ships no bundler and no CLI (D80).

The direction is enforced, not just documented: library crates never depend on driver crates, and
drivers depend on `sundae` directly and never on `sundae-core`, `sundae-macros`, or
`sundae-routing` (D69, D71). `scripts/check-deps.sh` checks both the transitive and direct rules
and rejects build/bundle/server logic inside driver sources.

## Two kinds of boundaries

Sundae has two boundaries that are easy to confuse:

- **Library boundary** — owned by `sundae`. The logical application model (pages, layouts, typed
  routes, root state scope, commands, extractors, guards) plus the seams a host needs: the history
  `History` trait with `MemoryHistory`, and `HostedApp`, the asset-free contract a host uses to
  create, visit, update, and render a generated app.
- **Platform boundary** — owned by downstream drivers. Iced window or wasm hosting, typed host
  configuration, and platform history implementations. The only planned future driver feature is
  persistent state storage via a library-defined trait.

The library does not know where bytes are stored or how a route is represented in a browser. A
driver does not know what a page or root state scope means.

## The application tree

At runtime the application has one model tree:

```text
App
├─ Root state scope            app-wide state owner
├─ active layout instance 1   state, messages, subscriptions
│   └─ active layout instance 2
│       └─ active page         state, messages, subscriptions
└─ Router                      current location, instance identities, history
```

Messages and commands move between these nodes:

```text
read-only extractors  ───────────►  down to views and update
messages / commands  ◄────────────  up to the owning node
```

The tree is not assembled by hand. The `routes!` macro reads the declared route table and generates
closed route values, matchit validation and runtime registration, message wrappers, and statically
resolved extractor glue. The runtime creates only the layout and page instances that are active for
the current location.

The route tree, the layout tree, and the state-ownership tree are the same tree. See
[Routing](routing.md), [Layouts](layouts.md), and [State](state.md).

## The Elm loop

Each owner has state, a message type, an update function, and optionally a view:

```text
message ──► owner.update(&mut state, message, extractors) ──► command
                                                              │
                               ┌──────────────────────────────┼──────────────────┐
                               ▼                              ▼                  ▼
                       task results                  messages to owners    navigation
                       return later                  applied now            resolved now

state ──► owner.view(&state, extractors) ──► element
```

`update` is synchronous. It may change the owner’s state and return a command. Async results arrive
later as new messages. Shared and layout-owned state is never mutated through a reference held by a
page; extractor inputs are borrowed read-only for the call. [Runtime](runtime.md) defines commands
and ordering; [State](state.md) defines ownership.

## The host seam

A host is the code that owns the iced application loop and a platform history implementation. Two
kinds exist:

- **Custom host (application-owned)** — an ordinary iced `main` that implements `History` (or uses
  a supplied one), creates the generated app through `HostedApp`, and drives
  `update_with_history`, history flushing/events, subscriptions, and `view`.
  `examples/ledger/driver` is the reference: a third driver crate outside the built-in pair, built
  on the public facade and re-exported iced.
- **Platform driver** — the downstream `sundae-vanilla-driver` and `sundae-web-driver` provide
  `run_app::<App>(...)` over the same `HostedApp` and `History` seams, plus platform history
  implementations (`NativeHistory`, `WebHistory`). The generated app does not know which host is
  driving it.

`HostedApp` lives in the library because it describes the app side of the seam; the history
implementations, iced setup, and `run_app` live downstream because they are platform integration
(D71). Drivers are lean: hosting and `History`, with persistent state storage as the only planned
additional responsibility.

## Explicit topology

The route table is one Rust declaration in a module:

```rust
// src/routes.rs
routes! {
    root state {
        layout shell::Shell {
            "/" => home::Page,

            "/users" {
                layout users::Layout {
                    "/" => users_index::Page,

                    "/{id}" (id: UserId) {
                        layout user_tabs::Layout {
                            "/" => user_tabs::overview::Overview,
                            "/posts" => user_tabs::posts::Posts,
                        }
                    }
                }
            }
        }
    }
}
```

The root state block owns app-wide state; path blocks add path prefixes and typed captures; layout blocks add runtime ownership and chrome around
their contents; pages are leaves. Pages and layouts are referenced by module/type, but they do not
carry URLs. The table is scanned by nothing. It is expanded by a proc macro, and its module
dependencies are tracked by Cargo like any other Rust code.

This is the module-based routing model: topology is declared where the modules are composed, not
inferred from a directory hierarchy. The first version uses one root table per application.
Separately composed subtrees and spreads are deferred because they hide ancestor layout context and
complicate extractor requirements and cross-table validation; they can be reconsidered without
changing the ownership model.

## Boundaries that stay clean

- `sundae-core` does not depend on a driver crate, iced widgets, or a renderer. It refers to history
  only through the `History` trait.
- Pages and layouts depend on the facade and iced widgets, never a driver crate. They return owned
  `View`/borrowed `Element` values and commands through the facade.
- Layouts do not know child page types. They receive an already-mapped outlet element.
- Drivers do not define state or routing semantics. They provide hosts and platform history
  implementations (and later persistent state storage), and use only the public `sundae` API.
- Static files and platform I/O are neither library nor driver state: storage, HTTP, clipboard,
  time, and assets belong to the application's own platform code or crates (D62, D70).
- `HostedApp` is the only host-facing trait in the library; it carries no environment, no asset
  strategy, and no iced widget type.

See [Crates](crates.md) for the concrete crate graph and [Platform drivers](delivery/drivers.md) for
the driver boundary.
