# Open questions

These are genuine design choices and implementation risks, not missing prose. Each should be settled
with a small prototype or written decision before the affected implementation is considered stable.
Settled calls are indexed in [Decisions](decisions.md).

## Route tree and generated API

- **Duplicate layout types on one chain.** `Scope<module::Layout>` identifies an ancestor by layout
  module type. Mounting the same layout type twice in one ancestor chain would make that extractor
  ambiguous. Decide whether the route macro rejects duplicate layout types along a chain or whether
  there is a route-node marker/disambiguator.
- **Reusable subtrees and multiple page mounts.** Both are deliberately out of the first version.
  If added later, subtrees need cross-table conflict rules and ancestor extractor requirements;
  multiple mounts need per-mount identity rules. They are deferred design questions, not v1 work.

## Layouts and navigation

- **Layout identity updates.** The default is remount when an identity-bearing capture changes. A
  future “update in place” policy would need an explicit contract and a rule for what happens to
  child state that depended on the old value.
- **Kept-alive pages.** Not in the first version. If added, it must be an explicit page cache with a
  key and eviction policy, distinct from shared state and not a hidden preservation rule.
- **Parallel outlets and transitions.** The tree can host them later. They need instance and identity
  rules before becoming API.
- **Stable widget identity.** The model preservation rule is settled. The exact keying helpers needed
  to keep scroll and focus attached to persistent chrome across outlet replacements need testing in
  iced.
- **Redirect diagnostics.** The hop limit is settled at 8 with a development chain report and a
  release not-found fallback. The exact report structure and tests are part of the router prototype.

## State and effects

- **View projection ergonomics.** The extractor mechanism, `Path<T>` (single capture or
  ordered tuple/struct for several captures), `PathTail`, `Query<T>` (wrapping `Result`), and
  `RouteInfo` are settled (D30, D32); page and layout lifecycle methods are declared in
  `#[sundae::page]` / `#[sundae::layout]` inherent impls (D79), app shared state is one root state
  scope composed in ordinary Rust (D73), and layout modules implement `LayoutOwner` manually for
  their read-only view. Owned `View<Message>` outputs are the default view form (D60).
  `FromRef<'a>` alone makes a shared view an extractor (D77); derive helpers for repeated
  `LayoutOwner` projections and remaining lifetime-free projection ergonomics remain deferred until
  real apps show the shape.
- **Root-state composition helpers.** Handwritten app-root coordination inside the root state module
  is the v1 rule. A composition helper or derive is deferred until real applications show the repeated shape.
- **Operation identity for shared requests.** Root-state sub-reducers own their keys for in-flight and cached work.
  Whether core offers a small `LoadState<T>` helper without becoming a query library is deferred.
- **Page-owned work with shared results.** A page task may update a shared cache when it finishes,
  unless the work must survive leaving. A typed “run in shared scope, observe from page” helper is
  deferred; the ownership rule is fixed.
- **Development inspection.** A state/action log or time-travel tool would be useful. It should
  consume ordinary messages through an opt-in observer without requiring owners to adopt a special
  trait; its API is deferred.

## Library and metaframework boundary

- **`HostedApp` name and shape.** The asset-free host contract stays in the library for now (D71).
  Whether the name should change, and what it would take to move it downstream, is open until a
  second host implementation exercises it. Moving it down would require a supported public
  integration surface instead of the hidden `AppHandle` machinery.
- **Umbrella crate vs direct driver dependencies.** Today applications depend on `sundae` plus one
  driver crate (`sundae-vanilla-driver` or `sundae-web-driver`). A downstream umbrella crate
  (working name `sundae-app`) could re-export the hosts behind driver cfgs, or the current direct
  dependencies may be clearer; decide after real apps and a third-party driver exist.
- **Workspace paths.** The driver and CLI crates live under `crates/` and `crates/sundae-drivers/`.
  Moving them into a `metaframework/` directory is cosmetic; keep unless the workspace grows.
- **Static files for web apps.** Bundles copy no asset directory (D70). Applications serve or fetch
  their own static files; whether a documented convention (for example a `static/` folder copied by
  an application script or a downstream dev tool) is worth adding will follow real applications.
- **Native `bundle` after assets.** Once `VanillaDriver::bundle` is only “Cargo build + copy the
  executable,” it is close to redundant with `cargo build`. Keep it as the uniform driver contract
  unless real use shows the web driver is the only one that needs bundling.

## Drivers

- **Project-linked driver ergonomics.** The library API is `DriverRegistry` + `execute`; ergonomics
  for registering a linked third-party driver from an xtask or custom runner still follow real
  third-party use. There is no external process protocol (D64).
- **Deployment.** Drivers are local bundle tools. Installers, remote deployment, and hosted-dev
  previews are not in scope until local bundling is solid.

## Application platform I/O

- **Cross-platform I/O ergonomics.** Sundae ships no capability traits, providers, widget kit, or
  asset abstraction (D61, D62, D70): applications use iced widgets directly and choose their own
  platform crates (`gloo`, `web-sys`, `ureq`, `arboard`, and so on), wrapping them in `cfg`-selected
  functions or an application-owned module when code is shared between native and web. Whether a
  documented pattern or tiny example helper is warranted will follow real applications; no framework
  capability layer is planned.
