# Roadmap

The order below proves the ownership and routing model before building delivery machinery around it.
Each step should produce tests that the next step depends on.

## 1. Route tree and driver core

- Define a pure route-tree model with path scopes, layout nodes, pages, typed captures, wildcards,
  and identity keys.
- Implement `sundae-routing` path composition, capture parsing, matchit validation, and a
  matchit-backed router wrapper; implement reverse routing and the active instance chain.
- Define the `Driver` trait and an in-memory history driver with tests.
- Implement common-prefix comparison, mount/unmount order, identity checks, and stale-result
  rejection for page and layout instances.
- No macros and no windowing yet. The tree is constructed directly in tests.

## 2. State and command semantics

- Define owner-free command values carrying own tasks, upstream messages, and at most one navigation
  intent.
- Implement the synchronous drain and ordering rule: update, ancestor message waves, navigation,
  then tasks and subscriptions. Add the wave cap, `try_batch` conflict error, and debug/release
  conflict behavior.
- Prove page, layout, and app-domain ownership with reducers that do not depend on iced widgets.
- Add a small fake capability environment for deterministic async tests.
- Write tests for stale page results, shared work surviving navigation, guards seeing updated state,
  and conflicting navigation intents.

## 3. Explicit route table macro

- Implement `routes!` for one root table with path scopes, layout blocks, pages, typed captures, and
  guards.
- Validate the complete table with a macro-time matchit probe and generate the runtime matchit
  registration, closed route values, reverse routing, message wrappers, and extractor glue.
- Add compile-fail tests for duplicate paths, matchit conflicts, invalid or untyped captures,
  catch-alls in scopes, and ambiguous matches.
- Mount real page and layout modules and prove that generated dispatch reaches the correct owner.
- Keep the generated API small enough for rust-analyzer and readable in rustdoc.

## 4. Layouts, extractors, and state sharing

- Implement layout blocks, outlets, generated message wrapping, and preservation across child
  navigation.
- Prototype and implement extractor dispatch: borrowed shared projections through `FromRef`,
  `Scope<'_, Layout>` handles, typed `Path`/`Query` values, and guard/page/layout function adapters.
- Add layout state, read-only descendant views, and typed messages to ancestor layouts.
- Implement guards at scopes, layouts, and pages with `Allow`, `Redirect`, and `NotFound`, including
  re-evaluation on preserved layouts, the 8-hop redirect limit, and development loop diagnostics.
- Implement app shared state as user-composed domains with projection extractors.
- Test route changes that keep, replace, and drop layouts, including dynamic captures, page
  wildcards, and query-only changes.
- Verify widget identity for common persistent chrome cases such as a scrollable sidebar around a
  changing outlet.

## 5. Kit and native target

- Build the initial widget set and typed theme tokens on iced.
- Implement `sundae-vanilla-target` with the host iced stack, embedding strategy, native history driver, and
  restart-on-rebuild development.
- Connect generated pages and layouts to a real window and widget tree.
- Test asset dimensions and embedded image/font loading.
- Prove that a small native app can be written using only the facade, route table, pages, layouts,
  and kit.

## 6. Assets in release builds

- Implement `asset!`, metadata parsing, logical descriptors, and compile-time missing-file errors.
- Implement the native embed path and web URL descriptor path.
- Build the pre-compile release manifest and content-hash pipeline, embedding identities and
  emitting explicit Cargo rebuild dependencies for changed files and generated hook outputs.
- Test incremental native and web release builds for source, hook-generated, and newly generated
  assets, and verify that a failed copy never reports a successful artifact.

## 7. Web target

- Compile and run the same application through iced’s wasm/WebGL canvas path.
- Generate the minimal hosting document, wasm-bindgen glue, and distribution directory.
- Implement the browser history driver and same-application navigation.
- Add the development server, unhashed development assets, rebuild orchestration, and reload channel.
- Verify route restoration on reload, history back/forward, staging of assets, and honest failure
  output when a rebuild fails.
- Keep the web target on the public target API; no core route or state code should know it is web.

## 8. Hooks, target toolbox, and third-party targets

- Extract the build/dev toolbox used by native and web into `sundae-target`.
- Rewrite built-in targets on that API and test that they use no private path.
- Implement `sundae-build` hook parsing, validation, DAG ordering, watching, process cleanup, the
  pre-compile `build.rs` entry point, and manifests/stamps.
- Forward raw `[target.<name>]` configuration tables to targets with target-owned validation before
  Cargo.
- Define and test the external target process protocol with a small non-Rust target fixture once the
  built-in targets use only the public target API.
- Add compile-fail and snapshot tests for target, extractor, and capability diagnostics.

## 9. CLI and starter projects

- Implement `sundae new` with a native starter and a native-plus-web starter.
- Implement `sundae dev` and `sundae build` as thin coordinators over target implementations.
- Ensure `cargo run` on native works without the CLI for projects without CLI-only hooks.
- Verify generated projects build from a clean checkout and from an incremental edit.

## Cross-cutting gates

- `trybuild` tests for generated trait and macro diagnostics.
- Platform CI for process cleanup and path handling on Unix and Windows.
- A small example application used by every target, so route, state, asset, and hook behavior is
  exercised end to end rather than only in unit tests.
- Documentation kept current with generated API names; design text does not promise syntax that the
  macros do not implement.
