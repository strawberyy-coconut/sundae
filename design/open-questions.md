# Open questions

These are genuine design choices and implementation risks, not missing prose. Each should be settled
with a small prototype or written decision before the affected implementation is considered stable.
Settled calls are indexed in [Decisions](decisions.md).

## Route tree and generated API

- **Generated runtime glue entry point.** Settled by D43: `routes!` accepts a top-level `shared = Type;`
  header and `domain field = module;` registrations and generates the `App` runtime, typed message
  envelopes, and extractor context. Remaining follow-ups are the `init` command channels beyond tasks
  and generated owner subscriptions rather than the entry-point shape.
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

- **View projection ergonomics.** The extractor/handler mechanism, `Path<T>` (single capture or
  ordered tuple/struct for several captures), `PathTail`, `Query<T>` (wrapping `Result`), and
  `RouteInfo` are settled (D30, D32); shared domains register with `routes!` and layout modules
  implement `LayoutOwner` manually for their read-only view (D43). Owned `View<Message>` outputs are
  the default view form (D60); derive helpers for repeated `FromRef`/`Extractor`/`LayoutOwner`
  projections and remaining lifetime-free projection ergonomics remain deferred until real apps show
  the shape.
- **View glue under `default-features = false`.** Generated `App::view` currently names the facade
  `Element` alias from `kit`, and the generated `HostedApp` implementation does the same; headless
  apps with `shared` but without `kit` cannot use that generated method. Decide whether to gate the
  view method behind a config/feature switch or always require the facade kit for UI-enabled apps.
- **Cross-domain coordination helpers.** Handwritten app-root coordination is the v1 rule. A
  domain-event or composition helper is deferred until real applications show the repeated shape.
- **Operation identity for shared requests.** Domains own their keys for in-flight and cached work.
  Whether core offers a small `LoadState<T>` helper without becoming a query library is deferred.
- **Page-owned work with shared results.** A page task may update a shared cache when it finishes,
  unless the work must survive leaving. A typed “run in shared scope, observe from page” helper is
  deferred; the ownership rule is fixed.
- **Development inspection.** A state/action log or time-travel tool would be useful. It should
  consume ordinary messages through an opt-in observer without requiring owners to adopt a special
  trait; its API is deferred.

## Assets

- **Remote assets and optional assets.** Integrity checksums, fetch policy, fallback, and
  `option_asset!` need a concrete API. Local root-relative declarations are the v1 surface.
- **Generated asset ergonomics.** The first manifest stage accepts explicit logical declarations or
  walks the configured `[app] assets` root (D37); hook outputs expose many files through a generated
  manifest or Rust module of asset declarations whose exact constant/module shape is still open.
- **Runtime-only URL manifest.** The baseline embeds hashes from a pre-compile manifest. If
  asset-only web redeploys become important, a runtime manifest mode needs a matched-pair deployment
  contract; it is deferred.
- **Asset path extensions.** Module-relative paths, aliases, and per-asset strategy overrides are
  deferred beyond root-relative declarations.

## Hooks and build tooling

- **Long-running hook readiness protocol.** Readiness currently comes from process liveness plus
  declared outputs appearing or changing, with a timeout; an explicit readiness or structured-log
  protocol over stdout/stdio remains deferred.

## Targets

- **External target protocol evolution.** JSON-lines protocol v2 is implemented with handshake,
  capability declarations, build/dev requests carrying raw target configuration, logs, artifacts,
  structured errors, and `stop`/cleanup (D50). Reload streaming and further protocol version
  evolution remain deferred.
- **Project-linked target orchestration ergonomics.** The initial library API is `TargetRegistry` +
  `execute_with_registry` (D40); ergonomics for registering a linked target from an xtask or
  custom runner still follow real third-party use.
- **Deployment.** `run` is local. Installers, remote deployment, and hosted-dev previews are not in
  scope until local delivery is solid.

## Kit and platform

- **Widget inventory.** The initial set (text roles, button, text input, image, container/card,
  column/row/stack, scrollable) and the no-sealed-element boundary are implemented (D35); further
  catalog additions and the exact kit-vs-raw-iced boundary still follow real application use.
- **Theme API.** The immutable token value organization is settled (D35). Additional component
  style override helpers and tuned light/dark palette values remain open to iteration.
- **Capability list.** Coarse named capability traits (clock, HTTP, storage, clipboard) and real native/browser providers are implemented; the remaining question is how optional capabilities are surfaced at widget bounds.
