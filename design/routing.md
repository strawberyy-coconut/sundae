# Routing

Sundae uses module-based routing: one explicit Rust route table declares the complete set of
locations, while pages and layouts live in ordinary modules. Routes are not discovered from files,
attributes on page types, or a runtime registry.

## The route table

A single `routes!` invocation at the application root describes the tree:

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

                        // Under /users/{id}, but not wrapped by user_tabs::Layout.
                        "/billing" => user_billing::Page,
                    }
                }

                // Under /users, but not wrapped by users::Layout.
                "/about" => users_about::Page,
            }

            layout auth::Layout {
                "/login" => auth_login::Login,
                "/register" => auth_register::Register,
            }
        }
    }
}
```

The table has three structural node kinds and one optional root scope:

- `root state { ... }` is the app root state scope. It wraps the whole table, owns the
  app-wide `State`, `Message`, `update`, and `subscriptions`, and has no view or outlet.
  Omitting it gives an implicit unit root with no messages. There is no domain
  registration syntax: composing app state from smaller reducer modules is ordinary Rust
  inside that module.
- A **path block** adds a path prefix, typed captures, grouping, and inherited policy. It
  does not create a runtime instance by itself.
- A **layout** wraps every route in its block in a persistent runtime node with optional
  state, chrome, and an outlet. It contributes no path of its own.
- A **page entry** is always a leaf and is reached at the prefix contributed by its
  enclosing path blocks plus its own path segment.

Structural rules:

- A layout block is lexical. A route is wrapped by a layout when it is inside that block,
  and excluded by placing it as a sibling outside the block. A path block may contain both
  layout blocks and unwrapped pages.
- Path blocks and layout blocks can nest in either order. A path block adds URL segments;
  a layout adds ownership and chrome. The common “layout at a prefix” shape is a path block
  containing a layout, which is two nodes in the route tree.
- A table without a root layout is valid; the route tree then starts at its entries. A
  top-level `layout` block is an ordinary layout node at the root, not a special form.
- `"/"` is an index page at the current prefix. It can coexist with child path blocks at
  the same prefix.
- Only pages are navigable. A URL that matches a path-block prefix but no page is not a
  route.
- Entries are separated by commas; trailing commas are allowed. Semicolons are rejected.
- Guards follow the node they apply to: `"/admin" [guard = admin::require_admin] { ... }`,
  `layout admin::Layout [guard = admin::require_admin] { ... }`, or
  `"/settings" [guard = admin::require_admin] => user::Settings`. Each bracket admits one
  guard; repeat the attribute for multiple guards.

The macro always generates the closed runtime — route values, `App`, `AppMessage`, and the
concrete `Cmd<M>` alias — while the root state scope stays a user module. The root state
scope's `Message` is the only app-wide message type; composed sub-reducers use the same
`Cmd<M>` alias or a narrower command type in ordinary Rust.

The first version permits one root table per application and one mount per page module. Reusable
subtrees and spreads are deliberately absent: the route tree is also the layout and ownership tree,
so a separately declared subtree would not know its ancestor layout types or the extractors the
pages require. For application-sized route sets, explicit nesting is more valuable than spread
composition. See [Decisions](decisions.md).

## Paths and parameters

Paths are composed from the root downward. A leading or trailing slash on a nested segment is
normalized at the join, and the result is checked for duplicate separators and invalid empty
segments.

Path syntax is a restricted subset of matchit’s pattern language:

- static segments are literal text;
- `{name}` is a full-segment named capture;
- `{*rest}` is a trailing catch-all and is allowed only in a page entry, never in a path block or
  layout prefix;
- matchit’s prefix/suffix captures (such as `/img-{id}.png`) and escaped brace forms are rejected by
  Sundae’s path parser; the table only supports whole-segment captures and a final wildcard.

Captures are declared and typed once where they are introduced:

```rust
"/users/{id}" (id: UserId) {
    layout user_tabs::Layout { ... }
}
```

Semantics:

- A capture introduced by a path block is available to the layout and every descendant page through
  typed extraction. `id` is declared and typed once, not repeated on each child page.
- A capture introduced directly on a page entry belongs to that page. Changing it remounts the
  page. A capture introduced at a scope is identity-bearing for that block and all descendants; a
  change remounts the owning node and everything below it.
- Capture names must be unique within a full path. Duplicate names in nested nodes are a compile
  error rather than one silently shadowing the other.
- Capture values are parsed into their declared types through serde before a page or layout is
  initialized. A failed parse means no route matched, not a page constructed with a partially valid
  parameter. Every named capture in the path must have a declared type; there are no implicit string
  captures.
- A wildcard `{*rest}` is typed as a validated `PathTail` newtype exposing its segments rather than a
  raw string slice. It is allowed only as the final segment of a page entry and is identity-bearing
  for that page: changing the tail remounts the page. It does not participate in a path-block
  identity because path blocks cannot declare one.

Pattern matching has deterministic precedence: static segment, then full-segment capture, then
trailing wildcard. Overlapping static and capture entries are valid when those priority rules
choose one. Entries with the same effective shape or with no deterministic precedence are rejected
when the tree is expanded, not resolved by declaration order.

Query strings and fragments are not part of route identity. They do not select a different page or
remount a layout. The raw query and fragment are route context and are preserved by
`Cmd::push(route)` / `Cmd::replace(route)`; `Cmd::push_to(NavTarget)` / `Cmd::replace_to(NavTarget)`
set them explicitly and clear any part the target omits. A typed `Query<T>` extractor is built from
serde with a URL-form codec and returns a `Result`; a parse failure is ordinary page data, not a
route miss. Query data belongs to the current location, not to app shared state.

## Matching and validation

Path handling is owned by `sundae-routing`, a small crate shared by `sundae-macros` and
`sundae-core`. It owns joining, normalization, capture parsing, matchit pattern construction,
probing, and `PathTail` validation, so compile-time checks and runtime matching cannot disagree
about what a path means.

The macro sees one complete root table and does all topology validation during expansion:

- `routes!` assembles each leaf page’s full path and builds a throwaway `matchit::Router` from the
  paths. Any insertion conflict becomes a `compile_error!` at the offending entry; the macro tracks
  declared patterns so it can name the earlier conflicting route too.
- Invalid path forms, duplicate captures, unsupported matchit syntax, and capture limits are rejected
  before the probe. The macro also generates the route index and typed extraction glue from the same
  table.

Generated runtime code registers that same static table into one `matchit::Router<RouteId>` built
once at application startup and calls its `at` method on the normalized path. There is no public
runtime route registration API; the router is closed and populated only by generated code. matchit
performs the actual path matching, while generated glue maps a match to the closed route value,
deserializes typed captures, evaluates guards, and computes the layout chain.

The router table cannot be precomputed inside the macro as static data: matchit’s `Router` is opaque
and not const-constructible, which is why matchit is used as a compile-time validator and a runtime
matcher rather than a code generator. Building the table once at startup is a small fixed cost and
removes the need for a hand-written matcher.

## Resolution and generated values

The macro sees the complete tree and generates:

- a closed `Route` value enum with flat CamelCase variants named from the page module path;
- generated constructors and `path()` for reverse routing, requiring every typed parameter;
- generated `Route::parse_target(target) -> Result<NavTarget<Route>, MatchError>`, the inverse of
  `path()` plus raw query and fragment, used to decode return targets and other stored locations;
- matching from a normalized path to a route plus typed captures;
- the ordered layout chain for each route;
- instance keys for every layout and page, including which captures identify that instance;
- extraction glue for shared projections, scoped layout handles, and route values.

Page commands use the generated concrete `pub type Cmd<M> = sundae::Cmd<M, Upstream, Route>;` alias so owner modules do not need a per-message trait impl. Application code constructs links from generated route values rather than formatting paths:

```rust
let route = Route::Users(UserRoute::Post { id });
Cmd::navigate(route)
```

The exact enum and constructor spelling is illustrative; the contract is that constructing a link
cannot omit a required parameter or produce a path that does not correspond to a mounted route.
Reverse routing and runtime matching are generated from the same path patterns.

Matching is performed from the generated table rather than by a user-supplied registry. A path that
does not resolve to a leaf page produces the app’s not-found state. The root layout may wrap
not-found output, but layout nodes that did not match a page are not instantiated.

## History and the History trait

Navigation state is owned by the router. Platform history is hidden behind the `History` trait that
the library defines and a host implements:

```rust
pub trait History {
    fn current_path(&self) -> String;
    fn push(&mut self, path: &str);
    fn replace(&mut self, path: &str);
    fn back(&mut self);
    fn forward(&mut self);
}
```

- `MemoryHistory` is the library's in-memory implementation with explicit inspection, used in tests
  and as the basis for `NativeHistory` in the downstream native driver.
- `WebHistory` in the downstream web driver (or an application-provided equivalent) reads the
  browser location, calls `history.pushState` and `replaceState`, and turns `popstate` into
  external history events.
- `NativeHistory` keeps a path stack and cursor, with an optional deep-link source for the initial
  entry. Back and forward move the cursor and emit the same event type.

`History` answers only “where is the location?” and “change the recorded location.” Events are not
a trait method: implementations expose their own event queue (`MemoryHistory::take_events`), and
the host folds each `HistoryEvent` back into the app through
`HostedApp::handle_history_event`. The `History` implementation does not parse routes, construct
page state, or decide whether navigation is allowed.

A page or layout requests navigation through a typed `Nav` intent returned in a command:

- `Push(route)` adds a history entry, preserving the current query and fragment;
- `Replace(route)` replaces the current entry, preserving the current query and fragment;
- `PushTo(NavTarget)` and `ReplaceTo(NavTarget)` add or replace using an explicit route, query
  string, and fragment; absent query/fragment parts clear the current ones;
- `Back` and `Forward` ask the `History` implementation to move and wait for the resulting history event;
- `None` does nothing.

Commands carry at most one navigation intent. Across a synchronous ancestor-message drain, at most
one intent may be produced; a second distinct intent is a programming error handled as described in
[Runtime](runtime.md). The router resolves the target location, evaluates guards with current state,
and only then updates the history and the active tree. Browser-initiated history changes and link
activations enter through the same resolution path. A redirect is a replace, so it does not leave
the denied location in the back stack. `visit` records a `Replace` when a guard redirect changes the
entered target; hosts flush it at startup with `HostedApp::visit_and_flush(history)`.

## Instance lifetime and stale results

The router keeps the active chain as instances keyed by route-tree node and identity-bearing
parameters:

```text
[shell layout] → [user_tabs layout id=42] → [Posts page]
```

On a transition it compares the target chain with the current one:

- a common prefix of nodes with equal keys stays mounted;
- the first differing node and everything below it are unmounted;
- the new suffix is initialized from the top down;
- a page with the same key and only a changed query string stays mounted;
- changing an identity-bearing parameter remounts the node that introduced it and all descendants.

Every page and layout instance has an identity for the duration of its mount. Messages, task
results, and subscriptions carry or are checked against that identity. When an instance is replaced,
results addressed to the old instance are discarded. This is the navigation-epoch guarantee: an
async load started for user 1 cannot write into the page now showing user 2, even though both use
the same Rust page type.

State that must deliberately survive a remount or navigation is not stored in the page. It is lifted
to a still-mounted layout or app shared state, where its owner decides when it is cleared. See
[State](state.md) and [Layouts](layouts.md).

## Guards and not-found

A guard is a synchronous policy check attached to a scope, layout, or page entry. It receives
read-only extractors for shared state, mounted ancestor layout handles, and matched route values,
and returns `Allow`, `Redirect(Route)`, `RedirectTo(NavTarget<Route>)`, or `NotFound`. `Redirect`
replaces the route while preserving the current query and fragment; `RedirectTo` supplies an
explicit target. Guards run after synchronous state updates and before the target subtree is
mounted or unmounted. There is no in-place deny outcome; a rendered denial is state owned by a
layout or page. For return-to flows a guard redirects to the login route with a `next` parameter
built from `RouteInfo::location()`; the login page decodes it with `Route::parse_target` and
replaces itself with the typed target via `Cmd::replace_to` after sign-in. Keeping the target in the
URL makes the flow reload-safe on the web. The guard contract and loops are described in
[Layouts](layouts.md).

Not-found is an app-level state, not a page under the route tree. Redirect chains are resolved before
committing history. A redirect loop is bounded and becomes a development diagnostic rather than an
infinite loop.
