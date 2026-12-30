# Diagnostics

Sundae prefers a readable failure before compilation or at the smallest Rust span available. A build
that cannot produce a valid application should not get far enough to fail with unrelated unresolved
imports or, worse, produce an application that silently does nothing at runtime.

## Failure order

1. **Configuration validation** before invoking Cargo: manifest syntax, target selection, paths,
   hook declarations, and option combinations.
2. **Macro expansion** during `cargo check`: route table syntax, path and parameter rules, asset
   declarations, and generated item validity.
3. **Trait and feature errors** from generated references: a page, layout, or guard whose extractor
   parameters the active tree cannot supply, a view output that is not an iced element, or an
   impossible feature pair.
4. **Composed build checks** for facts that no single macro invocation can see, such as target-level
   conflicts or hook outputs. These report before the final artifact is assembled.
5. **Runtime errors** only for genuinely dynamic facts: a URL with no matching page, a failed
   remote asset fetch, an I/O failure, or a panic in application code.

The route table is one macro invocation in the first version, so all topology checks happen during
normal macro expansion. Target and hook checks happen before Cargo. No check is deferred to the first
navigation when it can be known at build time.

## Route table diagnostics

The macro checks the whole visible tree using the shared `sundae-routing` path rules and a matchit
probe:

- invalid path syntax, malformed joins, and unsupported matchit forms;
- duplicate routes after normalization and any matchit insertion conflict;
- capture names that collide, are untyped, or are not allowed on a node, including a catch-all in a
  scope or layout;
- a page entry with children, or a layout block or scope with no reachable page;
- two entries that can match the same location without deterministic precedence;
- a page, layout, or guard whose extractor parameters cannot be supplied;
- a guard return value that is not the closed `Guard` type.

Errors point at the table token that introduced the problem. When a route conflict comes from the
matchit probe, the macro tracks declared full paths so it can name the earlier conflicting entry as
well. When an error concerns a page module referenced by the table, the message names the module and
states which extractor is missing. A missing extractor that can be represented as a trait bound
should remain a normal Rust trait error with `#[diagnostic::on_unimplemented]` explaining the
requirement in domain terms.

## Target validation

Targets declare the compilation conditions they support in machine-readable metadata and in their
crate features. The CLI checks the requested target and compile target before invoking Cargo, and
forwards the raw `[target.<name>]` table to the target for validation:

```text
error[target]: target `web` requires a wasm compilation target; found `x86_64-unknown-linux-gnu`
  help: use `sundae build --target web` or select the native target
```

```text
error[target]: invalid [target.vanilla] configuration: invalid type: integer `42`, expected a string
```

A malformed `[target.<name>]` table is reported as `error[config]` by the CLI. Targets deserialize
their own configuration, apply defaults, reject unknown keys, and report validation failures before
hooks or Cargo start; external targets return the same information as structured error frames.
Configuration errors should name the key, the value, and the supported alternative when the target
knows them.

The same constraints are enforced when Cargo is invoked directly:

- mutually exclusive target features produce one `compile_error!` sentence at the crate root;
- unsupported target/platform feature combinations are expressed as unsatisfied trait bounds or
  `compile_error!` at the boundary that needs them;
- a target crate that cannot compile for the selected platform uses `cfg` and `compile_error!` so
  the first error explains the target mismatch rather than listing missing platform imports.

The CLI gives the better message when it is used. The `compile_error!` path is the backstop for
`cargo build`, tests, rust-analyzer, and third-party build tools. The two checks share the same
metadata so they cannot drift into different opinions about what is supported.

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
- Errors in a route table or asset declaration point at the relevant token in that declaration.
  Missing sibling lifecycle functions such as `init`, `update`, `view`, `subscriptions`, `Message`,
  or `State` point at the module token in the route/domain declaration (for example `home` in
  `"/" => home::Page` or `counter` in `domain counter = counter;`), not at the whole `routes!`
  invocation.
- Errors the macro can attribute to a referenced page or layout item name that module even when the
  generated wrapper is what ultimately fails.
- Handler signature mismatches (`init`, `update`, `view`, `subscriptions`, guards, layout outlet
  views) use `#[diagnostic::on_unimplemented]` notes stating the expected parameter and return shape;
  a non-element `view` output reports that the type is not a valid view output and names the expected
  facade `Element`/`View`. A layout missing `LayoutOwner` names the layout type, the missing trait, and gives
  the implementation shape.
- `asset!` errors include the logical path, the resolved filesystem path, and whether the file was
  missing, unreadable, or had an unsupported form.

Generated code is not the primary diagnostic surface. Where possible the macro emits an explicit
`compile_error!` with a primary span on user tokens instead of letting a type error surface inside
the expansion.

## Hook and asset errors

Hook failures include the hook name, command, working directory, exit status, and last stderr lines.
A missing command says whether it was expected on `PATH` or supplied by configuration.

Asset pipeline failures name the asset, its source, its intended destination, and the operation that
failed (hashing, copying, or manifest lookup). A release build that would emit a URL with no file
behind it fails before the artifact is reported as built.

Cargo output is not swallowed or reformatted into a single opaque line. Sundae adds context around
it and preserves its exit status.

## Runtime diagnostics

Runtime failure is reserved for conditions that cannot be known statically:

- a location with no route renders the app’s not-found state;
- not-found results from a guard follow the router’s redirect/deny policy;
- failed storage or network work performed by application code is a typed message handled by its
  owner;
- the development server may present a reload overlay for a compile or hook failure, but a release
  build never contains a fallback state that pretends a missing page or asset is present.

Platform features owned by the application (for example browser clipboard permissions) may degrade
with a visible warning when unavailable at runtime, as handled by the application's own messages.
Sundae itself does not silently switch the application to a different target or replace a missing
control with a no-op.
