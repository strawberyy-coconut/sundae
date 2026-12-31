# Pages

A page is a leaf route and the smallest route-owned state scope. It owns state used only by itself,
renders an element, and returns effects as commands. A page does not declare its URL and is not
discovered from its file location; the route table mounts it.

## Module contract

A page module contains ordinary Rust items whose lifecycle functions take their own state where
applicable plus read-only extractor parameters:

```rust
// src/pages/user/posts.rs
pub struct Page {
    draft: String,
    saved: bool,
}

pub enum Message {
    DraftChanged(String),
    Save,
    Saved(Result<(), SaveError>),
}

pub fn init(session: session::View<'_>) -> (Page, Cmd<Message>) {
    let _ = session;
    (Page { draft: String::new(), saved: false }, Cmd::none())
}

pub fn update(
    page: &mut Page,
    message: Message,
    session: session::View<'_>,
) -> Cmd<Message> {
    match message {
        Message::DraftChanged(value) => {
            page.draft = value;
            page.saved = false;
            Cmd::none()
        }
        Message::Save => Cmd::task(save(page.draft.clone())).map(Message::Saved),
        Message::Saved(result) => {
            page.saved = result.is_ok();
            Cmd::none()
        }
    }
}

pub fn view(page: &Page, session: session::View<'_>) -> View<Message> {
    let _ = session;
    /* ... */
}
```

Views return the owned `View<Message>` alias (an `Element<'static, Message>`) by default, so
ordinary page code needs no lifetime annotations. A view that deliberately borrows state or
shared data for one render can still return `Element<'a, Message>` with an explicit lifetime; that
is the opt-in zero-copy form.

The names and exact extractor list are illustrative; the responsibilities are not. A page function
declares only the read-only inputs it needs:

- app shared state through lifetime-aware projections from `Shared`, such as
  `session::View<'_>`, or a `FromRef`-style extractor from the root state;
- ancestor layout views and typed senders through `Scope<'_, module::LayoutType>`;
- typed route values through `Path<T>` for declared captures, `PathTail` for trailing wildcards,
  and `RouteInfo` for route metadata;
- typed query data through `Query<T>`, which returns a `Result` owned by page logic.

The generated glue constructs those extractors statically from the matched route and active layout
instances. The page never names a generated context type and does not implement a context trait. A
page or guard that asks for an input the active tree cannot supply fails through an extractor bound
at compile time.

Extraction is synchronous and read-only. The page never receives mutable access to shared or layout
state, a `History` implementation, or a mutable handle to another owner. It requests effects through commands: messages to an
ancestor owner, typed navigation, or tasks built from the owner's messages and futures
(`Cmd::task(Task::future(...))`). No extractor hands out an owned state handle that could be stored
across calls.

Exact dispatch for borrowed extractors (higher-ranked lifetimes and generated function adapters) is
an implementation prototype tracked in [Open questions](open-questions.md). The ownership rule is
settled: shared and layout views are borrowed for one call, never cloned into persistent page state.

There is no `#[page("/path")]` attribute on this module. Path, nesting, layout, and guards belong to
the route table so the topology can be read in one place and checked as a whole.

## Identity and lifetime

A page instance is created when its leaf route becomes active and is dropped when it is replaced or
a layout ancestor is unmounted. It receives a fresh `init`. There is no implicit kept-alive page
cache in the first version; preserving data across visits is a deliberate decision made by lifting
it to a persistent layout or app shared state.

A page instance’s identity includes its route-tree node and identity-bearing captures at or above
it, including a capture or wildcard introduced on the page entry itself. Query-string changes do not
create a new page; the page receives the new query through its extractors. A parameter change that
alters the page key creates a new page and prevents results from the old page from being applied.

A page module has one mount point in the first version. Reusing presentation between pages is done
with shared functions, ordinary component functions, or layout chrome — not by mounting the same page module in
two places. Extractor signatures already keep pages independent of a generated context type, so
multiple mounts can be reconsidered later without changing page code; the route table and identity
rules stay single-mount until that design is needed.

Page-local state is not visible to layouts or siblings. If a layout needs to show a summary of page
state, that information belongs in an ancestor layout or app shared state and is updated through
messages, or the UI is composed inside the page instead.

## Initialization and loading

`init` runs after route parameters are parsed and guards have allowed the transition. It may read
extractors, such as checking whether a shared cache already has data, and it may return a command.

Two loading choices are expected and distinct:

- **Page-owned load.** `init` or `update` starts a page task; the result returns to the page. If the
  page leaves first, the result is discarded. This fits drafts, page-local previews, and work that
  has no meaning without the page.
- **Shared-owned load.** The page sends a message asking the root state scope to ensure a resource is loaded.
  The root state starts and owns the request, the page observes its status from an extractor, and the
  result survives navigation. This fits resources read in several places.

A page should not duplicate a resource loading state that already lives in the root state. Choosing an
owner is the same decision as choosing the lifetime of the result.

Page-owned async work does not need an explicit cancellation token to be correct. Its result is
addressed to the page instance that started it; if that instance is gone, the router drops the
result. A task that performs an externally visible irreversible effect should be owned by the root
state or an app workflow so navigation does not accidentally make its outcome unobservable.

A page that needs the result added to a shared cache may send a root-state message when its own task
completes. If the work must survive the page leaving, the root state owns the request from the start.
There is no typed “run in shared scope, observe from page” helper in the first version; the ownership
rule is fixed even though that convenience is deferred.

## Rendering

`view` builds an `Element` from iced widgets (re-exported as `sundae::widget`) and page messages. It
is pure with respect to application state. Layout chrome is supplied by ancestor layouts; a page does not wrap itself in
the app shell.

Widget-local state such as focus, text selection, and scroll position belongs to iced’s widget tree,
not to the page model. The page model stores what the application needs to reason about and persist,
such as the text value or which tab is selected. Stable widget identity keeps that local state
attached across ordinary rerenders.

## Platform I/O

Sundae injects no capability environment and owns no storage, HTTP, clipboard, or clock traits. When
a page or root-state module needs platform I/O, it constructs a command from its own client or async function,
for example `Cmd::task(Task::future(async move { ... }))` over an application-owned client. Native
and web differences are handled by the application through `cfg`-selected code or an
application-owned wrapper crate; `gloo`, `web-sys`, `ureq`, `arboard`, and similar crates are
ordinary dependencies. Async results return as messages, and the ownership and stale-delivery rules
above still apply. The framework only supplies the logical seams its own semantics need: the
history `History` and the host-facing `HostedApp` contract.

## Pages are not components

A page is a route-owned Elm instance with navigation lifetime. Reusable UI belongs in ordinary
component functions that take props and return elements. There is no requirement that
every visual component become a page, a layout, or a framework-registered state owner.

Within a page, state shared by several subviews can be owned by the page model and passed down as
plain data. It does not need a framework scope or root-state ownership until it must outlive the page.
