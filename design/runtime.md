# Runtime

Sundae does not implement an event loop. It uses iced's runtime for tasks, subscriptions, windowing
on native, and the host's browser history implementation on web. Sundae adds the composition layer above an owner's update
and view: commands that address ancestors, navigation intents, and deterministic effect ordering.

## Generated app runtime

`routes!` is a topology compiler: it always generates the headless runtime glue in addition
to the route values and message wrappers. It knows nothing about the root state's message
code except the module that owns it:

```rust
routes! {
    root state {
        layout shell::Shell {
            "/" => home::Page,
            "/users/{id}" (id: UserId) => user::Page,
        }
    }
}
```

- `root module { ... }` is the optional app root state scope. `module` exposes `State`,
  `Message`, `update(&mut State, Message) -> Cmd<Message>`, and `subscriptions(&State)`.
  The generated runtime constructs `State` with `Default` unless the host supplies it through
  `App::new(state)`. Omitting the root block yields an implicit unit root with no messages.
- Page types implement the `Page` contract through `#[sundae::page]` on an inherent impl with
  `init`, `update`, `view`, and `subscriptions`.
- Layout types implement `LayoutOwner` for their read-only descendant view and message type and
  the `Layout` contract through `#[sundae::layout]` on an inherent impl with the same methods.
- Root-state composition is ordinary Rust. Smaller reducer modules inside the root state
  module are not framework declarations and use the generated `Cmd<M>` alias directly.

The owner contract is intentional and checked at compile time. The attribute macro reads each
method's extractor parameter list and generates direct extractor calls and contract impls beside
the inherent impl, so each owner keeps plain Rust method signatures with no generated context type
and no tuple-arity inference. `routes!` resolves only the page or layout type path and calls the
contract helpers; missing methods are reported by the attribute macro at the impl, wrong return
types surface against the contract method, wrong view outputs report the non-element type in route
terms, and a layout without `LayoutOwner` names the missing trait and the layout type. The UI
compile-fail suite covers these cases.

`Cmd<M, U, R>` carries tasks (`M`), upstream messages (`U`), and navigation (`R`) as explicit
effect type parameters. Generated route tables export `pub type Cmd<M> = sundae::Cmd<M, Upstream, Route>;`
for owner modules, removing per-message trait impls. `Upstream` is a concrete internal enum with
one `Shared(root::Message)` variant plus one variant per layout message; every variant addresses
a strict ancestor of the emitter in the static route tree.

Expansion generates the closed internal types inside a `#[doc(hidden)] pub mod __sundae` and
re-exports only `Route`, `App`, `AppMessage`, and `Cmd` from the table module: route table
matcher, `AppUpstream`, `RootMessage`, one node-message enum per layout (layout's own message
plus direct child payloads), the page/layout state containers, `AppMessage` (an alias for the
core `RoutedMessage` envelope: UI wrappers plus instance-addressed page/layout task results
and root-state messages), and the state/message wrapper enums. It also emits a small
`__SundaeAppSpec` adapter describing how those types initialize, update, view, and subscribe
to their owners. Owner lifecycle arms return commands and subscriptions in their owner-message
wrapper enum; core addresses page and layout work with the live instance id and lifts it into
the app envelope, so generated arms do not repeat routing plumbing.

The runtime state machine itself lives in `sundae-core` as a generic `Runtime<S: AppSpec>`, so it is
compiled once rather than duplicated in every expansion. The generated `App` is a thin wrapper over
that runtime with its route accessors; core blanket implementations supply its `RuntimeApp`,
`HostedApp`, extractor, and layout-lookup traits through an `AppHandle` marker. It provides:

- `App::new(shared)` and `App::visit(target)` for route matching, guard resolution, and mounting;
- `App::update(message)` for one complete runtime turn (dispatch, upstream drain, navigation
  resolution, init-command settlement, then task/subscription collection);
- `App::location()`, `pending_history_action()`, `take_history_action()`, `flush_history(history)`,
  `update_with_history(history, message)`, `handle_history_event(event)`, and `navigate(history, target)`
  for history integration; a guard redirect during `visit` records a pending `Replace`;
- `App::take_pending_tasks()` for tasks produced while mounting during a direct `visit`;
- `App::view()` for the active page and layout chain as a message-mapped `Element` (generic layout
  views receive the mapped outlet as their final parameter and lift their own message through
  `From`; page/layout extractors resolve against `App` as the view context; views return owned
  `View<Message>` elements by default, and borrowed `Element<'a, Message>` remains supported when a
  view deliberately borrows shared or route data for the render lifetime);
- `RuntimeApp::subscriptions` batches active page and layout subscriptions (addressed with their
  live instance ids) plus the persistent root-state subscription, lifting all messages into `AppMessage`;
- Page and layout `init` command tasks, upstream messages, and navigation intents are all processed
  through the same turn engine as updates; init navigation re-runs guards and can mount new owners,
  with history actions reported for the host to apply and subscriptions collected after the chain settles;
- `App::route()`, `page_id()`, `layout_ids()`, `guard_loop()`, and generated `page_*`/`layout_*`
  accessors named after the route variant in snake case;
- `HostedApp` for the default-shared app: driver crates call `A::create()`, `visit` (or the
  provided `visit_and_flush(history)` for startup), `update_with_effects`, `flush_history`,
  `handle_history_event`, `take_pending_tasks`, `subscriptions`, and `view` without each app
  copying a platform host loop.

The generated app implements `HostedApp` with `type View<'a> = sundae::Element<'a, AppMessage>`.
Platform hosts live in the driver crates: `sundae_vanilla_driver::run_app::<App>(WindowConfig)` and
`sundae_web_driver::run_app::<App>(WebConfig)` own the iced application callbacks, history
implementation, not-found fallback, fonts, and (native) `--headless`/`SUNDAE_HEADLESS` mode. The browser host
also wraps app messages so it can poll history and lifts generated subscriptions into the same
message type. A generated application's `src/main.rs` only names `routes::App` and calls the driver's
`run_app`.

`RuntimeApp::resolve_navigation` reports a [`HistoryAction`] through `TurnEffects`: command pushes and
replacements apply after guards allow, guard redirects become replacements, and `Back`/`Forward`
ask the `History` implementation to move without remounting until the resulting history event is delivered through
`App::visit`/`handle_history_event`. `App::navigate` resolves a link target through guards before
pushing the final location (or replacing on redirect). `visit` records a `Replace` when a guard
redirect changes the entered target (route, query, or fragment); hosts apply it with
`HostedApp::visit_and_flush` at startup and flush after each history event, so the recorded location
never stays at a denied URL.

Guard functions return `sundae::Guard<Route>`: `Allow`, `Redirect(Route)` (preserves the current
query and fragment), `RedirectTo(NavTarget<Route>)` (explicit route, query, and fragment), or
`NotFound`. A guard `NotFound` clears the mounted tree to the app not-found state; a redirect loop
records the attempted route chain in `guard_loop()`. The evaluation closure passed to
`resolve_guards` receives the candidate route plus the current query string and fragment, and
`GuardResolution::Allowed` carries the final `NavTarget`.

Return-to flows use `RedirectTo` with a query parameter rather than hidden router memory. The guard
builds the target from `RouteInfo::location()`, and the redirect target parses the parameter back
with the generated `Route::parse_target(target) -> Result<NavTarget<Route>, MatchError>` before
issuing a typed command:

```rust
// guard
Guard::RedirectTo(NavTarget::new(Route::LoginPage).with_param("next", &info.location()))

// login page after reading Query<LoginQuery { next: Option<String> }>
let target = Route::parse_target(next)?;
Cmd::batch([
    Cmd::send(state::Message::SignIn { name }),
    Cmd::replace_to(target),
])
```

`Route::parse_target` runs the generated route matcher, decodes typed captures, and preserves the
raw query and fragment; invalid or tampered targets are ordinary `MatchError`s.
Each page and layout `init`/`update` call receives a private extractor context exposing the shared
type, matched captures, query, route metadata, wildcard tail, and mounted ancestor layouts for
`Scope` handles. Upstream messages drain synchronously in emission order, and task results
addressed to an unmounted page or layout instance are discarded.

## One update shape

Every state owner — the root state scope, a layout, or a page — follows the same shape: its own state, a typed
message, read-only extractor parameters, and a returned command.

```rust
pub fn update(
    state: &mut State,
    message: Message,
    session: session::View<'_>,
    scope: Scope<'_, SomeLayout>,
) -> Cmd<Message>
```

The names and extractor list are illustrative. An owner declares only the inputs it needs as
extractor parameters: borrowed projections from app shared state, typed ancestor layout handles,
and typed route or query values. Extraction is synchronous and read-only. It never yields mutable
access to another owner's state or an owned handle that could outlive the call.

`init` has the same shape and returns the initial state plus a command. `view` is a pure projection
of state and read-only extractor inputs into an element. View code does not navigate, start tasks,
or mutate shared state. Layout and page views may additionally receive route information and an
outlet as described in [Layouts](layouts.md) and [Pages](pages.md).

## What a command contains

A command is a value describing work to perform after the update returns:

```rust
pub struct Cmd<M, U = (), R = ()> {
    tasks: Task<M>,                 // results delivered back to this owner
    upstream: Vec<U>,               // messages for ancestor owners
    navigation: Option<Nav<R>>,     // at most one navigation intent
}
```

The exact API is illustrative, but the three channels are distinct:

- **Own tasks** deliver their result as a message to the owner that created them. A page task
  produces page messages; a layout task produces layout messages; a root-state task produces
  root-state messages.
- **Ancestor messages** are state changes requested from an owner above the caller: a page may send
  a message to its parent layout or to the root state scope. A `Scope` extractor’s typed `send` operation
  or `Cmd::send` builds the upstream message; the generated glue knows the destination statically and
  never performs a runtime lookup. An ancestor message is not a direct call into another reducer
  from the page’s update.
- **Navigation** asks the router to push, replace, go back, or navigate to a typed route. A command
  carries at most one intent. `Cmd::push(route)` and `Cmd::replace(route)` preserve the current
  query string and fragment; `Cmd::push_to(target)` and `Cmd::replace_to(target)` take a
  `NavTarget<Route>` (route plus explicit query and fragment) and replace them, where an absent
  query or fragment clears it. `NavTarget::with_query` sets a raw query, `with_param` appends a
  percent-encoded pair, and `with_fragment` sets the fragment. A page can therefore change its own
  query/fragment without leaving the typed route table; a query-only change keeps the page and
  layouts mounted. `Cmd::try_batch` returns a typed conflict error if combined commands disagree;
  `Cmd::batch` panics in debug builds with the call site and keeps the first intent in resolution
  order in release builds.

All channels are values. A task runs only after the synchronous state transition has completed.

## Ordering

For one root update, the order is fixed:

1. Dispatch the incoming message to its owner and run that owner’s `update`.
2. Drain messages emitted to ancestor owners synchronously in emission order. Messages emitted by
   an owner while handling an upstream message join the tail of the same queue. Applying an
   ancestor message never runs async work inline. The drain needs no cap: upstream messages only
   address strict ancestors in the static route tree, so the queue always terminates.
3. Resolve the resulting navigation intent. Guards see the state produced by steps 1 and 2.
   Navigation resolves once, after the entire drain. Every navigation intent produced during the
   drain is collected: a second intent is a programming error with the emitting owners named; debug
   builds panic and release builds keep the first intent in resolution order.
4. Settle any commands produced by owners initialized while mounting, resolving navigation they
   request until no init commands remain. Because init navigation can mount an owner whose init
   navigates again, this loop has a separate hop limit of 64; exceeding it reports the owner chain.
5. Start the collected tasks and subscriptions.

Tasks and subscriptions deliver results as later messages. This ordering makes “update session,
then navigate to the login page” predictable: a login guard observes the new session. It also means
a page never sees stale shared state after its own emitted change; the rerender after the update
uses the updated state.

## Effects and platform I/O

Effectful operations are represented by tasks and subscriptions the owner returns in its command:

- own tasks built with `Cmd::task(Task::future(...))` or `Task::perform`, over any future the
  application supplies;
- subscriptions to clocks, input sources, sockets, or browser events;
- navigation intents.

Sundae injects no capability environment (D62). Storage, HTTP, clipboard, time, and other platform
I/O are ordinary application dependencies on the platform crates chosen by the app (`gloo`,
`web-sys`, `ureq`, `arboard`, and so on); a cross-platform app wraps those behind its own `cfg`-selected
functions or a small application-owned module. Async results return as messages, so ownership and
stale-delivery rules are unchanged. Tests substitute whichever fake future or channel the
application's own code accepts.

A subscription belongs to its owner. Page and layout subscriptions are created and re-evaluated as
that instance updates, and disappear when the instance unmounts. Root-state subscriptions last as long as the application. This is the effect-side counterpart of state ownership.

## Message types are closed

The route table generates typed message wrappers for the layout tree. A layout node’s runtime message
is effectively:

```rust
enum NodeMessage {
    Layout(layout::Message),
    ChildPage(page::Message),
    ChildLayout(ChildNodeMessage),
}
```

Child messages pass through the generated wrapper directly to the child; a layout does not intercept
or rewrite them. Messages addressed to an ancestor from a descendant command are lifted by the same
generated routing. Extractor parameters are resolved from the same static tree; there is no runtime
type map or service lookup.

No message is stored as `Box<dyn Any>`, discovered by type ID, or broadcast through a global bus.
Every route from a message to a reducer is known at compile time.

## Why not signals or local reactive stores?

Rust already gives strong tools for the problem signals solve elsewhere: enums with exhaustive
matching, ownership, and `&mut` access to one model. Fine-grained reactivity in Rust adds runtime
dependency tracking, arena indirection, and closures that capture state, while making lifetimes and
sendability harder to reason about.

Sundae keeps the coarse-grained Elm update as the source of truth. Iced already handles widget-local
ephemeral state and efficient subtree reconciliation. Performance work belongs in stable widget
identity and memoized views, not in adding a second state graph.

## Testing

Updates are ordinary functions over values. A state module or page can be tested by constructing the
extractor values it asks for, calling `update`, and inspecting the returned command. The app can be
driven message by message with `MemoryHistory` and test-owned async channels. No global
runtime is required, and tests can run in parallel without sharing state.
