# Diagnostics

Sundae prefers a readable failure before compilation or at the smallest Rust span available. A build
that cannot produce a valid application should not get far enough to fail with unrelated unresolved
imports or, worse, produce an application that silently does nothing at runtime.

## Failure order

1. **Cargo and platform build errors** from the application's own build commands. Typed host
   configuration (`WindowConfig`) is ordinary Rust checked at compile time; there is no config file
   to parse and Sundae ships no build tool to add error layers.
2. **Macro expansion** during `cargo check`: route table syntax, path and parameter rules, and
   generated item validity.
3. **Trait and feature errors** from generated references: a page, layout, or guard whose extractor
   parameters the active tree cannot supply, a view output that is not an iced element, or an
   impossible feature pair.
4. **Runtime errors** only for genuinely dynamic facts: a URL with no matching page, an I/O
   failure, a missing static file fetched by application code, or a panic in application code.

The route table is one macro invocation in the first version, so all topology checks happen during
normal macro expansion. No check is deferred to the first navigation when it can be known at build
time.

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

## Platform and build diagnostics

Sundae ships no bundler or CLI (D80), so Cargo and the application's own build commands own build
errors. Within that path:

- mutually exclusive target features produce one `compile_error!` sentence at the crate root;
- unsupported target/platform feature combinations are expressed as unsatisfied trait bounds or
  `compile_error!` at the boundary that needs them;
- a driver crate that cannot compile for the selected platform uses `cfg` and `compile_error!` so
  the first error explains the platform mismatch rather than listing missing platform imports;
- driver options are typed Rust builders, so type and unknown-field errors arrive from `rustc` at
  compile time.

The application's own wasm build and wasm-bindgen commands are not reformatted by Sundae; their
output and exit status stay visible.

## Trait diagnostics

Generated extractor requirements and owner contract bounds use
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

- Errors in a page or layout module are normal Rust errors at the real source location.
- The `#[sundae::page]` and `#[sundae::layout]` attribute macros validate their impl locally: missing
  required methods, duplicate or unknown lifecycle methods, unsupported generics, and missing
  return types are reported on the method or impl in the owner's module.
- Extractor requirements are bounds on the generated contract impls. An owner that asks for an input
  the active tree cannot supply fails at the route entry with the extractor bound named.
- Errors in a route table point at the relevant token in that declaration. Route syntax rejects
  removed forms such as `scope`, `params { ... }`, `shared = ...;`, `domain ...;`, and semicolon
  separators with an error at the offending token.
- A missing owner contract (`Page` or `Layout`) names the owner type, the missing trait, and the
  attribute that provides it. A layout missing `LayoutOwner` names the layout type and the missing
  trait. A non-element `view` output reports that the type is not a valid view output and names the
  expected facade `Element`/`View`.

Generated code is not the primary diagnostic surface. Where possible the macros emit explicit
errors or trait bounds with primary spans on user tokens instead of letting a type error surface
inside the expansion.

## Build errors

Sundae does not wrap or reformat Cargo or wasm-bindgen output because it does not invoke them; the
application's build commands preserve their own diagnostics and exit status. There is no bundle
artifact report to keep honest (D80).

## Runtime diagnostics

Runtime failure is reserved for conditions that cannot be known statically:

- a location with no route renders the app’s not-found state;
- not-found results from a guard follow the router’s redirect/deny policy;
- failed storage or network work performed by application code is a typed message handled by its
  owner;
- a host never contains a fallback state that pretends a missing page is present.

Platform features owned by the application (for example browser clipboard permissions) may degrade
with a visible warning when unavailable at runtime, as handled by the application's own messages.
Sundae itself does not silently switch the application to a different driver or replace a missing
control with a no-op.
