# Diagnostics

Sundae prefers a readable failure before compilation or at the smallest Rust span available. A build
that cannot produce a valid application should not get far enough to fail with unrelated unresolved
imports or, worse, produce an application that silently does nothing at runtime.

## Failure order

1. **Request validation** before invoking Cargo: driver selection, compile-target requirement, the
   bundle manifest path, and the selected driver's own pre-Cargo checks. Typed host and driver
   configuration (`WindowConfig`, `WebBuild`, `VanillaDriver`) is ordinary Rust checked at compile
   time; there is no config file to parse.
2. **Macro expansion** during `cargo check`: route table syntax, path and parameter rules, and
   generated item validity.
3. **Trait and feature errors** from generated references: a page, layout, or guard whose extractor
   parameters the active tree cannot supply, a view output that is not an iced element, or an
   impossible feature pair.
4. **Runtime errors** only for genuinely dynamic facts: a URL with no matching page, an I/O
   failure, a missing static file fetched by application code, or a panic in application code.

The route table is one macro invocation in the first version, so all topology checks happen during
normal macro expansion. Driver checks happen before Cargo. No check is deferred to the first
navigation when it can be known at build time.

## Route table diagnostics

The macro checks the whole visible tree using the shared `sundae-routing` path rules and a matchit
probe:

- invalid path syntax, malformed joins, and unsupported matchit forms;
- duplicate routes after normalization and any matchit insertion conflict;
- capture names that collide, are untyped, or are not allowed on a node, including a catch-all in a
  scope or layout;
- a path block or layout block with no reachable page;
- two entries that can match the same location without deterministic precedence;
- a page, layout, or guard whose extractor parameters cannot be supplied;
- a guard return value that is not the closed `Guard` type.

Errors point at the table token that introduced the problem. When a route conflict comes from the
matchit probe, the macro tracks declared full paths so it can name the earlier conflicting entry as
well. When an error concerns a page module referenced by the table, the message names the module and
states which extractor is missing. A missing extractor that can be represented as a trait bound
should remain a normal Rust trait error with `#[diagnostic::on_unimplemented]` explaining the
requirement in framework terms.

## Driver validation

The CLI validates the selected driver and its compile-target requirement before invoking Cargo:

```text
error: driver `web` requires the `wasm32-unknown-unknown` compilation target; found `x86_64-unknown-linux-gnu`
  help: the `web` driver compiles for `wasm32-unknown-unknown`
```

It then calls the driver's `validate` method, which can reject an invalid request early (for example a
missing manifest) without starting Cargo. `Driver::bundle` reports failures as a `DriverError` with a
message and an optional help line; the CLI prints both and exits non-zero. There are no driver
configuration tables and no external driver error frames (D64, D65); driver options are typed Rust
builders, so type and unknown-field errors arrive from `rustc` at compile time.

The same constraints are enforced when Cargo is invoked directly:

- mutually exclusive target features produce one `compile_error!` sentence at the crate root;
- unsupported target/platform feature combinations are expressed as unsatisfied trait bounds or
  `compile_error!` at the boundary that needs them;
- a driver crate that cannot compile for the selected platform uses `cfg` and `compile_error!` so
  the first error explains the driver mismatch rather than listing missing platform imports.

The CLI gives the better message when it is used. The `compile_error!` path is the backstop for
`cargo build`, tests, rust-analyzer, and third-party build tools.

## Trait diagnostics

Generated extractor requirements and lifecycle handler shapes use
`#[diagnostic::on_unimplemented]` where stable Rust supports it. A missing implementation should say
what the application asked for and what the framework expects:

```text
error[E0277]: `()` is not a valid `view` output for a page or layout
  = note: `view` should return `sundae::View<Message>` (owned, no lifetime annotations) or borrowed
          `sundae::Element<'_, Message>`; build elements from iced widgets and finish with `.into()`
```

`trybuild` UI tests keep these messages stable. A change to a generated bound that turns a readable
explanation into a page of type noise is a regression.

## Macro spans

- Errors in a page module are normal Rust errors at the real source location.
- Errors in a route table point at the relevant token in that declaration. Missing sibling lifecycle
  functions such as `init`, `update`, `view`, `subscriptions`, `Message`, or `State` point at the
  module token in the route declaration (for example `home` in `"/" => home::Page` or `state`
  in `root state { ... }`), not at the whole `routes!` invocation. Route syntax rejects removed
  forms such as `scope`, `params { ... }`, `shared = ...;`, `domain ...;`, and semicolon
  separators with an error at the offending token.
- Errors the macro can attribute to a referenced page or layout item name that module even when the
  generated wrapper is what ultimately fails.
- Handler signature mismatches (`init`, `update`, `view`, `subscriptions`, guards, layout outlet
  views) use `#[diagnostic::on_unimplemented]` notes stating the expected parameter and return shape;
  a non-element `view` output reports that the type is not a valid view output and names the expected
  facade `Element`/`View`. A layout missing `LayoutOwner` names the layout type, the missing trait,
  and the shape of the implementation.

Generated code is not the primary diagnostic surface. Where possible the macro emits an explicit
`compile_error!` with a primary span on user tokens instead of letting a type error surface inside
the expansion.

## Build and bundle errors

Cargo output is not swallowed or reformatted into a single opaque line. Sundae adds context around
it and preserves its exit status. A driver reports an error when Cargo fails, when the expected
binary or wasm module was not produced, or when final assembly fails; `BundleArtifacts` is returned
only after the output is assembled, so a failed bundle does not report a successful artifact.

The web driver logs a warning when `wasm-bindgen` is unavailable and it emits the raw wasm fallback;
an actual wasm-bindgen invocation failure is a driver error.

## Runtime diagnostics

Runtime failure is reserved for conditions that cannot be known statically:

- a location with no route renders the app’s not-found state;
- not-found results from a guard follow the router’s redirect/deny policy;
- failed storage or network work performed by application code is a typed message handled by its
  owner;
- a bundle never contains a fallback state that pretends a missing page is present.

Platform features owned by the application (for example browser clipboard permissions) may degrade
with a visible warning when unavailable at runtime, as handled by the application's own messages.
Sundae itself does not silently switch the application to a different driver or replace a missing
control with a no-op.
