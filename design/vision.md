# Vision

## The problem

iced gives Rust a small, predictable runtime and a good renderer abstraction, but an application
still assembles its own routing, page lifecycle, and shared-state composition. Those pieces are
usually rebuilt differently in every project, and the seams between a persistent layout, its pages,
and app-wide state are where the subtle bugs live.

Sundae owns that application layer as a library for iced. It does not replace iced, and it does not
grow into a build system: delivery (hosting, bundling, and a CLI) is a separate, downstream
metaframework made of platform drivers that consume the library's public API.

## The pitch

**An Elm-style routing and state library for iced, with an explicit route tree, persistent layouts,
app-owned shared state, and a host seam that downstream drivers build on.**

```rust
// src/routes.rs — the complete route set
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
                            "/settings" => user_tabs::settings::Settings,
                        }
                    }
                }
            }

            layout auth::Layout {
                "/login" => auth_login::Login,
                "/register" => auth_register::Register,
            }
        }
    }
}
```

The root state block owns app-wide state; path blocks add paths and typed captures; layout blocks wrap the routes they contain. Page and layout
implementations live in ordinary Rust modules. Their URLs, nesting, and inherited policy live in
the route table. Adding a route is an explicit edit to Rust code, not the appearance of a file that
a build script happens to discover.

## Two layers

- **`sundae` — the library for iced.** Route tree, router, `routes!`, pages, layouts, shared state,
  commands, extractors, guards, subscriptions, the history `History` trait with `MemoryHistory`, and
  the host-facing `HostedApp` contract. Applications can depend on this alone and host it in an
  ordinary iced `main` (a custom driver).
- **The downstream metaframework.** Native and web delivery drivers (hosting, platform history
  implementations, wasm-bindgen staging, bundle folders) and the thin `bundle` CLI. It depends on
  `sundae` through its public API only, and never leaks back into the library.

## Goals

- **One state model everywhere.** Pages, layouts, and app-wide state use the same Elm rules: state
  has an owner, views read, messages go to the owner, and effects are values.
- **Explicit topology.** The route table is the complete route set. Layout nesting and state scopes
  are visible in one tree. No filesystem discovery, runtime registration, or global registry.
- **Persistent structure by declaration.** A layout survives navigation inside its block and is
  dropped when navigation leaves it. This is determined by the route tree, not by heuristics.
- **Typed boundaries.** Route parameters, reverse routing, messages, read-only extractors, and guard
  results are checked by Rust. Unsupported combinations fail during compilation.
- **A small host seam.** `History` and `HostedApp` are the only things a host needs to implement or
  drive; everything else about a platform stays out of the library.
- **Drivers own delivery, downstream.** Native and web differ in bundling, hosting, and process
  model. The library owns the logical app and does not pretend those differences do not exist; the
  metaframework owns them without being able to change the app model.
- **Ordinary Rust where it helps.** Pages and layout modules are normal modules with ordinary
  functions and types. Macros generate wiring, not a separate language for page logic.

## Non-goals

- A new UI runtime or fork of iced. Sundae uses `iced_core`, `iced_runtime`, and iced's renderers.
- A Sundae-specific renderer plugin API or custom paint backend. Hosts and drivers use the iced
  stack.
- Filesystem-based page discovery. Route topology is declared.
- Signals, fine-grained reactive stores, ambient event buses, or mutable global state handles.
- A Sundae-owned widget kit, theme token system, or utility-CSS compatibility layer. Views use iced
  widgets and iced styling directly; Sundae adds no styling layer of its own.
- A platform capability layer for storage, HTTP, clipboard, or time. Application code and platform
  crates such as `gloo`, `web-sys`, `ureq`, or `arboard` own that I/O; Sundae owns only the seams its
  own invariants need: the history `History` trait and the host contract.
- A framework asset abstraction. Applications own static files and how they are loaded or fetched;
  bundles copy no asset directory (D70).
- A CLI-heavy build tool (project templates, dev server, watcher, reload, config file). Delivery
  tooling belongs to the downstream metaframework, whose official CLI stays a driver-agnostic
  `bundle` tool (D63, D69).
- Generic framework scopes or dependency-injection containers. The owners are the app, layouts, and
  pages.

## Principles

1. **State has one owner.** Sharing means lifting state to a persistent ancestor, not handing out
   aliases to mutable data.
2. **Effects are returned, not performed in views.** `update` and `init` return commands; views only
   describe UI.
3. **The tree is the contract.** Route matching, layout lifetime, message wrapping, and state scope
   all come from the same declared tree.
4. **Build-time failures beat runtime surprises.** Invalid topology and bad parameters fail before
   an application is built.
5. **The library is complete without the metaframework.** `sundae` compiles and runs in an ordinary
   iced application with no driver or CLI crate; the metaframework is one consumer of its public
   API.
6. **Generated code stays closed.** Dispatch uses typed enums and monomorphized calls, not
   `inventory`, linker sections, `Box<dyn Any>` downcasts, or runtime route registration.

## Status

Sundae is in early implementation. Syntax sketches show intended shapes, not final APIs. Settled
decisions are indexed in [Decisions](decisions.md); current state and next work are in
[Roadmap](roadmap.md).
