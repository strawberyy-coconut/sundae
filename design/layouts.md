# Layouts

A layout is a persistent runtime node in the route tree. It owns optional state, wraps its
descendants in shared chrome, and receives an outlet for nested content. It is not a page-specific
wrapper and is not inferred from a URL prefix; the route table declares exactly which routes are
inside its layout block.

## Declaration

```rust
routes! {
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

        layout auth::Layout {
            "/login" => auth::Login,
            "/register" => auth::Register,
        }
    }
}
```

A layout block has no path of its own. A path block adds path segments and captures; a layout adds a
runtime node with state and chrome around every route in its block. To keep a route out of a layout,
place it outside that layout block at the appropriate parent path block. A path block containing a
layout is two nodes in the route tree; only the layout node creates an instance.

A layout module does not enumerate its children. It renders an outlet. Adding or removing a child
page does not change the layout source.

## Layout contract

A layout module exposes a model, message type, `LayoutOwner` read-only projection, and a
`#[sundae::layout]` impl with its lifecycle methods and view:

```rust
// src/layouts/user_tabs.rs
pub struct Layout { /* state owned by this layout instance */ }
pub enum Message { ToggleSidebar, SelectTab(Tab) }

impl LayoutOwner for Layout {
    type Message = Message;
    type View<'a> = UserTabsView<'a>;
    fn view(state: &Self) -> Self::View<'_> { /* ... */ }
}

#[sundae::layout]
impl Layout {
    pub fn init(session: session::View<'_>) -> (Layout, Cmd<Message>) { /* ... */ }

    pub fn update(
        layout: &mut Layout,
        message: Message,
        session: session::View<'_>,
    ) -> Cmd<Message> { /* ... */ }

    pub fn view<M>(
        layout: &Layout,
        route: RouteInfo<'_>,
        outlet: View<M>,
    ) -> View<M>
    where
        M: From<Message> + Clone + 'static,
    { /* ... */ }

    pub fn subscriptions(layout: &Layout) -> Subscription<Message> {
        Subscription::none()
    }
}
```

Layouts return the owned `View<M>` alias by default. The generic `M` is the generated parent node
message type; the layout module lifts its own `Message` through `From` and passes the outlet
through unchanged. A borrowed layout view that returns `Element<'a, M>` remains supported opt-in
when it borrows layout or shared state for one render. Because an owned outer layout returns a
`'static` element and cannot embed a borrowed outlet, an inner borrowed layout requires its
ancestor layouts to use the borrowed form as well.

The names and exact extractor list are illustrative; the responsibilities are not:

- Every lifecycle function receives its own state where applicable, the message, and read-only
  extractor parameters for the inputs it asks for. It does not receive a generated context type or a
  context trait.
- Shared inputs are projected from `Shared` through a lifetime-aware `FromRef`-style projection:
  `session::View<'_>` borrows the current session view for the call. A layout asks for a root-state view
  only when it uses one.
- Typed route values are requested through extractors such as `Path<T>` for declared captures and
  `RouteInfo` for route metadata.
- Ancestor layout inputs use `Scope<'_, module::LayoutType>`, which provides the ancestor’s
  read-only view and a typed sender. A layout never asks for its own `Scope`; own state is the
  `&mut Layout` parameter.
- `init` receives read-only inputs available before this instance mounts and initializes state for
  this instance. It may start page-owned work through the returned command.
- `update` owns this layout’s state and may return tasks, subscriptions, messages to ancestor owners,
  or navigation intents. It never mutates shared or ancestor state directly.
- `view` renders chrome around the outlet and may read route information and read-only extractors to
  highlight navigation. It does not know the child page’s concrete type or read child state.

The attribute-generated contract impls resolve every extractor statically from the active tree and
monomorphize the call. An extractor a node cannot supply is an unsatisfied bound or generated
diagnostic at compile time, not a runtime lookup.

A layout may expose a read-only view type for descendants, such as the current section or a loaded
record. Exposing every model field is discouraged; the projection is the layout’s contract.
Descendants request `Scope<'_, module::Layout>` and use its `.view()` projection and typed `.send(msg)`
operation. No mutable handle to the layout is ever handed out.

## Outlets and generated messages

The generated glue builds each layout node’s message type with its own message variant plus one
variant per direct child:

```rust
enum NodeMessage {
    Layout(users_layout::Message),
    ChildPage(page::Message),
    ChildLayout(ChildNodeMessage),
}
```

For an active tree, the router constructs the page view first, wraps it in the innermost layout, and
continues outward. The layout receives an outlet already mapped into the layout node’s message type.
A layout’s own controls map under `Layout`; child messages map directly under their child variant.
There is no separate generated outlet enum.

The layout cannot inspect, consume, or rewrite child messages. The generated runtime dispatches a
child message directly to the child instance. This avoids a common component failure where a parent
silently handles or transforms a child action. Layouts affect descendants through declared state,
extractors, guards, and the element in which the outlet is placed.

The outlet is an element, not a callback into child update functions. Building it does not run child
effects and gives the layout no mutable access to child state.

## Preservation

The active layout chain is determined by the matched page’s ancestors in the route table. On
navigation the router keeps the common chain of layout instances whose identity keys are unchanged.

For the tree above:

| Transition | What stays | What changes |
|---|---|---|
| `/users/1/posts` → `/users/1/settings` | shell, users, user 1 | page |
| `/users/1/posts` → `/users/1` | shell, users, user 1 | page |
| `/users/1/posts` → `/users/2/posts` | shell, users | user layout and page remount |
| `/users/1/posts` → `/users` | shell, users | user layout and page unmount |
| `/users` → `/` | shell | users layout and page unmount |
| `/users/1?tab=activity` → `/users/1?tab=posts` | everything | query/extractors only |

A layout instance’s identity is its route-tree node plus every identity-bearing capture introduced at
or above that node. Captures introduced only below it do not remount it. A path block has no identity
of its own; captures introduced on it flow into the layout nodes below.

Leaving a layout drops its state, subscriptions, and pending page- or layout-owned work. Shared work
started in the root state scope continues as described in [State](state.md).

Keeping the model instance is necessary but not sufficient to preserve widget-local behavior such as
scroll position or a focused control. The chrome’s widget subtree must retain a stable structure and
identity while the outlet changes; keyed widgets and stable wrapper nodes are used where iced would
otherwise treat a changed tree as a new subtree. Animated transitions between old and new outlets
are deferred.

## State scopes

Layouts are the intermediate owners in the state model. A layout can load data in `init`, store it in
layout state, expose a read-only projection, and let child pages read it. Navigation between its
pages does not reload it; leaving the layout drops it.

```text
App Shared                    session, settings, cross-route caches
└─ Users layout               section data and chrome state
    └─ User tabs layout       per-user section state
        └─ Posts page         page-only state
```

A page reads ancestor layout views through `Scope` extractors and requests changes by calling the
scope’s typed `send` operation. It cannot mutate the layout directly or read state from a sibling. A
layout cannot read a child’s state.

Data that must outlive the layout belongs further up, typically in app shared state. A layout is not
a cache that survives leaving the route; it is a cache with the lifetime of its block in the tree.

## Guards

A guard is a synchronous policy check attached to a path block, layout, or page entry:

```rust
"/admin" [guard = admin::require_admin] {
    layout admin::Layout {
        "/" => admin/dashboard::Page,
    }
}

"/settings" [guard = users::require_self] => user_tabs::Settings,
```

A guard is an ordinary function whose parameters are read-only extractors. It returns a closed
`Guard<Route>` value:

```rust
pub enum Guard<Route> {
    Allow,
    Redirect(Route),
    NotFound,
}
```

```rust
// src/admin.rs
pub fn require_admin(session: session::View<'_>) -> Guard<Route> {
    if session.is_admin() {
        Guard::Allow
    } else if session.is_signed_in() {
        Guard::NotFound
    } else {
        Guard::Redirect(routes::login())
    }
}

pub fn require_self(session: session::View<'_>, id: Path<UserId>) -> Guard<Route> {
    match session.user_id() {
        Some(current) if current == *id => Guard::Allow,
        Some(_) => Guard::Redirect(routes::users().index()),
        None => Guard::Redirect(routes::login()),
    }
}
```

Guards use the same lifetime-aware extractor projection as pages and layouts. Root-state views come from
`State`; captures are already parsed route values; ancestor scope handles are available only from
layouts already mounted above the guard. A guard on a layout cannot read that layout’s own state
because the layout has not been initialized when the guard runs. Query extraction in a guard remains
a `Result` and is not a guard outcome; guards decide policy explicitly.

Semantics:

- There is no `Deny` guard outcome. A layout or page that wants to render a denial state does so
  from its own state or shared state; the location remains mounted.
- Guards run after synchronous state updates and before the target subtree mounts or unmounts. A
  denied route never runs the target page or layout `init`, and no route state is created.
- Guards on preserved layouts are re-evaluated on every navigation into their subtree, so a session
  that loses a role cannot keep rendering protected pages merely because the layout instance already
  exists. If a guard now denies access, the subtree is left and the resulting redirect is resolved
  before the new page is mounted.
- A guard redirect is a history replacement. Redirects are resolved by re-running matching and
  guards, with a loop limit of 8 hops per navigation. Exceeding it is a development diagnostic that
  prints the route chain; release builds resolve to the app’s not-found state instead of looping.
- Guards do not wait for async work. If permission depends on a request, the request belongs to an
  root state and the page or layout renders loading, denied, or allowed from the resulting state.
  A guard only acts on state already available.

Guard signatures use the same extractor adapter machinery as pages and layouts; the guard
dispatcher is implemented for function arities where each parameter implements the extractor trait.
A missing extractor is a compile-time bound error. Tests can call the guard directly with fake
projections or scopes.

## Not included

- Pathless parent components nested inside a page. Those are ordinary UI composition within a page,
  not route layouts.
- Layouts as independently navigable routes. A layout without a matching leaf page has no location.
- Animated outlet transitions and parallel route slots. The tree model leaves room for them, but they
  are not part of the first delivery.
- Dynamically registered layouts. Layouts are declared in the route table and known to the generated
  dispatch.
