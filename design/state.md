# State

Sundae has one state model at every scale: the app, a persistent layout, and a page each own their
state and are the only code that mutates it. State is shared by lifting it to a persistent owner,
not by handing out references to mutable storage.

## Owners and lifetimes

```text
App
├─ Shared                    whole application
└─ layout node              while its subtree is mounted
    └─ layout node            while its subtree is mounted
        └─ page               while that page is mounted
```

The route tree is the ownership tree. Path scopes group and add URL segments or captures; layout
nodes are the runtime owners. A layout owns state shared by the pages beneath it and loses that state
when navigation leaves its block. A page owns state used only by that page. App shared state
persists across every route.

The rule for placing state is: **lift it to the nearest persistent owner that needs it.**

| State | Owner |
|---|---|
| Session, theme and preferences, feature flags | App shared state |
| Cross-route data caches and in-flight shared requests | App shared state |
| Toasts, global overlays, connection status | App shared state |
| Data and UI state shared by a section’s pages | That layout |
| Form contents, selection, loading state used by one page | Page |
| Shareable filters, search, pagination position | Route or URL |
| HTTP, storage, clock, clipboard, platform dialogs | Application-owned platform code |
| Hover, focus, scroll position | iced widget state |

Keeping shareable state in the route means it remains bookmarkable and participates in history. It
should not also be duplicated in app shared state.

## Downward reads, upward messages

A view receives state as read-only input. An update function receives its own state as `&mut` and
everything else as read-only extractors.

A page or layout declares only the read-only inputs it uses as extractor parameters:

- app shared state through lifetime-aware projections from `Shared`, such as
  `session::View<'_>`, or a `FromRef`-style projection from the root state;
- an ancestor layout’s read-only view and typed sender through `Scope<'_, module::LayoutType>`;
- the current typed route parameters and route information through `Path<T>`, `PathTail`,
  `RouteInfo`, and `Query<T>`.

The attribute-generated contract impls resolve each extractor statically from the active tree. They
borrow views for the duration of one call and never hand out an owned state handle. A layout has the same extractor
access for its ancestors; its own state is its `&mut Layout` parameter. A layout does not receive the
child’s state.

To change state it does not own, an owner returns a typed message addressed to that owner:

```rust
pub fn update(
    page: &mut Page,
    message: Message,
    session: session::View<'_>,
    user: Scope<'_, user_tabs::Layout>,
) -> Cmd<Message> {
    match message {
        Message::SignOut => Cmd::send(shared::session::Message::SignOut),
        Message::SelectTab(tab) => user.send(user_tabs::Message::SelectTab(tab)),
    }
}
```

The target of an ancestor message is determined by the static route tree and the extractor, not by
a runtime service lookup. An owner can address itself, an ancestor layout, or app shared state. It
cannot address a sibling or descendant, and it never receives a mutable handle to another owner.

Layout state is exposed to descendants through a deliberate read-only projection, not by making
every field of the layout model public. Pages depend on what the layout offers, not on how it stores
it.

## App shared state is the root state scope

App shared state is one root state scope: a user module named by `root state { ... }` in
`routes!` that exposes `State`, `Message`, `update`, and `subscriptions`. The framework
does not register a list of domains or generate an app-level message enum. Composing the
root state from smaller reducer modules is ordinary Rust inside that module:

```rust
// src/routes/state.rs
pub struct State {
    pub session: session::State,
    pub settings: settings::State,
    pub users: users::State,
}

pub enum Message {
    Session(session::Message),
    Settings(settings::Message),
    Users(users::Message),
}

impl State {
    pub fn update(&mut self, message: Message) -> Cmd<Message> {
        match message {
            Message::Session(m) => self.session.update(m).map_message(Message::Session),
            Message::Settings(m) => self.settings.update(m).map_message(Message::Settings),
            Message::Users(m) => self.users.update(m).map_message(Message::Users),
        }
    }
}
```

A composed reducer module is an ordinary Elm module: state, a message enum, update, and
optional tasks and subscriptions. It has no framework registration or special lifecycle.
It owns one coherent slice of persistent application state, such as session, settings,
notifications, or a cache per resource.

Root-state views are projected from `State` with the lifetime-aware `FromRef<'a>` trait
(`type Source = State`). Implementing `FromRef` alone makes the view an extractor wherever the
context exposes that source; there is no second `Extractor` impl to write. A page asks for
`session::View<'_>` and receives a borrowed read-only projection; it does not receive the whole
root state struct or an `Arc` handle. The projection is implemented by the composed module, not
looked up dynamically.

Composed reducers do not know about pages, routes, or one another. Cross-reducer
consequences are coordinated in the root state's `update` at the app root: for example,
signing out may clear the users cache and then request navigation to the login page. The
session reducer reports the outcome; the app decides the policy. There is no generic
store, atom, selector, or event bus; dependencies between state and UI stay visible in
types and exhaustive matches.

## Async work follows ownership

Tasks and subscriptions created by a page or layout deliver their results to that instance. When the
instance leaves, those results are dropped or rejected using its instance identity; a late response
from a closed page must not affect the new page at the same URL.

Work that must outlive navigation belongs to the root state scope:

- the root state starts the request and owns its status;
- a page observes the request’s state from an extractor and renders loading, success, or failure;
- the request continues after the page leaves, and its result is available on return;
- several pages can observe the same request without coordinating directly.

For example, a user page asks the users reducer in the root state to ensure a user is loaded. The cache owns the
in-flight entry, the page observes it while mounted, and the result remains after navigation.

A shared operation must not accept a callback into a page. If completion of a shared operation needs
to navigate or raise a global notification, that continuation is an app-level workflow owned by the
root state scope. This prevents shared work from retaining a stale page instance and keeps
navigation policy out of state reducers.

A page that needs to await a page-specific request should keep that request page-owned. A page that
needs the result added to a shared cache can send a root-state message when its task completes; if the
operation must complete even if the page leaves, it belongs to the root state from the start. There is no
typed helper for that pattern in the first version.

Each root-state sub-reducer chooses its own key for in-flight and cached work, such as a `UserId` map of load states.
Core offers no query library or generic request cache in the first version; a small `LoadState<T>`
helper can be added only if repeated root-state implementations show the same shape.

## Platform I/O is application code, not framework state

Sundae supplies no capability traits or host-provided service environment (D62). HTTP clients,
storage, clocks, clipboard access, and other platform APIs are ordinary dependencies of the
application, written against the crates that fit each platform (`gloo`, `web-sys`, `ureq`, `arboard`,
and similar). A cross-platform app wraps them behind its own `cfg`-selected functions or a small
application-owned module and constructs tasks with `Cmd::task(Task::future(...))`.

An observable result produced by platform I/O belongs in a state module. The client that performs
the operation does not. This keeps state deterministic and independent of the platform, and lets
tests substitute plain async channels or fake futures at the application boundary.

Persistence follows the same rule: the root state hydrates and saves through the application's own
storage code and owns its versioned representation and migrations. Hydration starts as a task at
application startup and renders an explicit loading state; it never blocks the first render.
`Shared` is not automatically serialized, and a state tree is not assumed to be stable across
releases.

## Development inspection

A state/action log or time-travel tool is deferred. When added it should observe ordinary messages
through an opt-in development dispatcher or wrapper, using each message’s `Debug` output where
available. Owners must not have to implement a special inspection trait; production builds should
compile the observer out.

## URL state is separate

The current route is owned by the router and its `History` implementation. It is not mirrored into app shared
state. Pages navigate by returning typed navigation intents; the router applies guards and updates
the `History` implementation.

When both URL and app state must change, the app coordinates them as an ordered command. Shared
messages are applied before navigation is resolved, so a guard observes the updated state. A page
does not mutate the history directly.

## Rejected alternatives

- **Mutable shared handles** (`Rc<RefCell<_>>`, `Arc<Mutex<_>>`): hidden aliasing, runtime borrow
  failures, and mutation that bypasses reducers.
- **Owned cloneable app-state handles as extractors**: views become snapshots that can go stale or
  keep state alive past its owner; Sundae extractors borrow for one call instead.
- **Signals or atoms as the foundation**: a second state graph with implicit dependencies and
  lifetimes, fighting the ownership model the rest of the design relies on.
- **A global event bus or service locator**: senders cannot see who handles a message, ordering is
  implicit, and tests become order-dependent.
- **Automatic global serialization**: couples every state module to a storage format and release history.

## Testing

Each root-state reducer and layout reducer is testable in isolation. Page and layout views can be rendered by
constructing the extractor values they ask for, such as borrowed view fakes and scope handles. At
the app level, `MemoryHistory` and test-owned async channels allow an integration test to drive
messages, inspect shared and layout state, and assert on rendered output without globals.
