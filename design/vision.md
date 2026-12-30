# Vision

## The problem

iced gives Rust a small, predictable runtime and a good renderer abstraction, but an application
still assembles its own routing, page lifecycle, shared state, asset delivery, development server,
and build pipeline. Those pieces are usually rebuilt differently in every project, and the web
build is where the seams show most: hashed assets live outside the binary, development wants
unhashed reloadable files, and native wants everything embedded.

Sundae owns that application layer without replacing iced. It does not introduce a second runtime,
a second widget paint model, or a second styling system.

## The pitch

**An Elm-style iced metaframework with an explicit route tree, persistent layouts, app-owned
shared state, logical assets, and delivery targets for native and web.**

```rust
// src/routes.rs — the complete route set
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
                        "/settings" => user_tabs::Settings,
                    }
                }
            }
        }

        layout auth::Layout {
            "/login" => auth::Login,
            "/register" => auth::Register,
        }
    }
}
```

Scopes add paths and typed captures; layout blocks wrap the routes they contain. Page and layout
implementations live in ordinary Rust modules. Their URLs, nesting, and inherited policy live in
the route table. Adding a route is an explicit edit to Rust code, not the appearance of a file that
a build script happens to discover.

## Goals

- **One state model everywhere.** Pages, layouts, and app-wide state use the same Elm rules: state
  has an owner, views read, messages go to the owner, and effects are values.
- **Explicit topology.** The route table is the complete route set. Layout nesting and state scopes
  are visible in one tree. No filesystem discovery, runtime registration, or global registry.
- **Persistent structure by declaration.** A layout survives navigation inside its block and is
  dropped when navigation leaves it. This is determined by the route tree, not by heuristics.
- **Typed boundaries.** Route parameters, reverse routing, messages, read-only extractors, and asset
  references are checked by Rust. Unsupported combinations fail during compilation.
- **Assets are logical.** Application code names an asset once. The target decides whether it is
  embedded or served by URL; the page does not know.
- **Targets own delivery.** Native and web differ in bundling, reload, and process model. The core
  owns the logical app and does not pretend those differences do not exist.
- **Ordinary Rust where it helps.** Pages and layout modules are normal modules with ordinary
  functions and types. Macros generate wiring, not a separate language for page logic.

## Non-goals

- A new UI runtime or fork of iced. Sundae uses `iced_core`, `iced_runtime`, and iced's renderers.
- A Sundae-specific renderer plugin API or custom paint backend. Targets use the iced stack.
- Filesystem-based page discovery. Route topology is declared.
- Signals, fine-grained reactive stores, ambient event buses, or mutable global state handles.
- A Sundae-owned widget kit, theme token system, or utility-CSS compatibility layer. Views use iced
  widgets and iced styling directly; Sundae adds no styling layer of its own.
- A platform capability layer for storage, HTTP, clipboard, or time. Application code and platform
  crates such as `gloo`, `web-sys`, `ureq`, or `arboard` own that I/O; Sundae owns only the seams its
  own invariants need: the history `Driver` and asset delivery.
- Generic framework scopes or dependency-injection containers. The owners are the app, layouts, and
  pages.

## Principles

1. **State has one owner.** Sharing means lifting state to a persistent ancestor, not handing out
   aliases to mutable data.
2. **Effects are returned, not performed in views.** `update` and `init` return commands; views only
   describe UI.
3. **The tree is the contract.** Route matching, layout lifetime, message wrapping, and state scope
   all come from the same declared tree.
4. **Build-time failures beat runtime surprises.** Invalid topology, bad parameters, and unsupported
   target configurations fail before an application is built.
5. **The target chooses delivery.** Embedding bytes and serving URLs are both correct; the target
   knows which one applies.
6. **Generated code stays closed.** Dispatch uses typed enums and monomorphized calls, not
   `inventory`, linker sections, `Box<dyn Any>` downcasts, or runtime route registration.

## Status

Sundae is in early implementation. Syntax sketches show intended shapes, not final APIs. Settled
decisions are indexed in [Decisions](decisions.md); implementation order is in [Roadmap](roadmap.md).
