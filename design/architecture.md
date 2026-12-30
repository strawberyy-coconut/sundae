# Architecture

Sundae is a layer above iced. It supplies the application structure — routes, layouts, state
composition, assets, and delivery — while iced supplies layout, widgets, events, and rendering.

## Layering

```text
                         application
                 routes! / pages / layouts / state
                              │
        ┌─────────────────────┼─────────────────────┐
        ▼                     ▼                     ▼
   iced widgets        sundae-core            sundae-macros
   (sundae::widget)    runtime, route tree,    routes!, asset!,
                       commands, target API   generated glue
        │                     │
        └──────────┬──────────┘
                   ▼
         iced_core / iced_runtime / iced_widget
                   │
                   ▼
       iced renderers and platform drivers

   sundae-core and sundae-macros share sundae-routing:
   path rules and matchit validation/matching

   delivery is selected separately:
   sundae-vanilla-target  → iced_wgpu / iced_tiny_skia, embedded assets
   sundae-web-target     → iced wasm canvas path, wasm-bindgen, embedded hashed assets, dev server
```

The application's Rust code depends on the facade (`sundae`) and the route table. It does not choose
a renderer, a bundler, or an asset strategy. Those are properties of the target build.

## Two kinds of boundaries

Sundae has two boundaries that are easy to confuse:

- **Logical application boundary** — owned by `sundae-core`. Pages, layouts, typed routes, state
  domains, commands, and logical assets. The target API lives on top of the core in `sundae-target`.
- **Delivery boundary** — owned by target crates. Compilation target and features, asset embedding
  or URL generation, artifacts, development server, reload transport, and execution.

The core does not know where bytes are stored or how a route is represented in a browser. A target
does not know what a page or a state domain means.

## The application tree

At runtime the application has one model tree:

```text
App
├─ Shared                      app-wide domains
├─ active layout instance 1   state, messages, subscriptions
│   └─ active layout instance 2
│       └─ active page         state, messages, subscriptions
└─ Router                      current location, instance identities, history driver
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

## Explicit topology

The route table is one Rust declaration in a module:

```rust
// src/routes.rs
routes! {
    layout shell::Shell {
        "/" => home::Page,

        scope "/users" {
            layout users::Layout {
                "/" => users::Index,

                scope "/{id}" params { id: UserId } {
                    layout user_tabs::Layout {
                        "/" => user_tabs::Overview,
                        "/posts" => user_tabs::Posts,
                    }
                }
            }
        }
    }
}
```

Scopes add path prefixes and typed captures; layout blocks add runtime ownership and chrome around
their contents; pages are leaves. Pages and layouts are referenced by module/type, but they do not
carry URLs. The table is scanned by nothing. It is expanded by a proc macro, and its module
dependencies are tracked by Cargo like any other Rust code.

This is the module-based routing model: topology is declared where the modules are composed, not
inferred from a directory hierarchy. The first version uses one root table per application.
Separately composed subtrees and spreads are deferred because they hide ancestor layout context and
complicate extractor requirements and cross-table validation; they can be reconsidered without
changing the ownership model.

## Boundaries that stay clean

- `sundae-core` does not depend on a target crate. It refers to history and URLs only through
  target-provided interfaces.
- Pages do not depend on the target. They return iced elements (built through `sundae::widget`) and
  commands through the facade and core.
- Layouts do not know child page types. They receive an already-mapped outlet element.
- Targets do not define state or routing semantics. They provide drivers, assets, build pipelines,
  and execution.
- Views do not decide whether an asset is embedded or remote. They use logical assets and the target
  resolves them.
- Platform I/O is neither core nor target state: storage, HTTP, clipboard, and time belong to the
  application's own platform crates. Targets own only delivery seams (D62).

See [Crates](crates.md) for the concrete crate graph and [Delivery targets](delivery/targets.md) for
the target contract.
