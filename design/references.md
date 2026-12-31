# References

Upstream projects and prior art that informed the design. A reference here is not an endorsement of
every part of that project.

## iced

- [iced](https://github.com/iced-rs/iced) — the runtime, element model, widgets, and renderers Sundae
  builds on. The design is based on iced 0.14, current at the time of writing.
- iced issue [#282](https://github.com/iced-rs/iced/issues/282) — accessibility discussion. Relevant
  to what Sundae and iced can honestly promise and what native platform integration still lacks.
- [`iced_page_router`](https://crates.io/crates/iced_page_router) — an earlier page-router approach
  for iced. Useful as a small example of routing above the runtime, and as a contrast to generated,
  tree-owned layouts.

## Route tables, matching, and extractors

- [axum](https://github.com/tokio-rs/axum) — the router and extractor model whose explicit route
  declaration style informed module-based routing, and whose `FromRef`/`Path`/`Query` extractor
  ergonomics informed Sundae’s read-only extractor parameters. Sundae borrows the signature shape,
  not axum’s owned or request-rejecting state semantics.
- [matchit](https://docs.rs/matchit) — the radix-trie path matcher axum uses. Sundae uses it both
  inside macro expansion to validate the complete route table and at runtime as the compiled route
  matcher, behind a shared routing crate.
- **Roundhouse** (`axum-roundhouse`, sibling project) — route tables declared in the module tree,
  composed explicitly with path groups and spreads, with no discovery or runtime registry. Its
  `roundhouse-path` crate demonstrates sharing path normalization and matchit probing between
  compile-time and runtime checks, and its `{name}`/`{*rest}` syntax and `serde_html_form` query
  extraction influenced Sundae. Roundhouse uses spreads because API tables compose across modules;
  Sundae’s first version keeps one application table because its route tree also carries layout
  ownership and extractor requirements.

## Framework tooling and delivery

- [Dioxus](https://github.com/DioxusLabs/dioxus) — prior art for a Rust UI framework with an
  Elm-like component model. Its `dx` CLI is an example of a CLI-heavy metaframework whose tooling
  owns templates, dev serving, hot-patching, asset collection, and platform bundling. That weight is
  tied to features Sundae does not own (its own runtime and hot-patch seam, linker-collected assets,
  fullstack server functions, mobile bundlers); it informs the decision to keep Sundae's library
  and drivers free of bundling and CLI tooling (D80).

## Elm architecture and Rust

- The Elm Architecture's update/view separation, composed state, and commands as values are the
  direct model for Sundae's runtime. The application of the same model to child components, parent
  messages, and effects shaped [Runtime](runtime.md), [State](state.md), and [Layouts](layouts.md).
- Rust's ownership and exhaustive `match` are why this design keeps a single mutable owner and typed
  closed message enums instead of a signal graph. [Vision](vision.md) and [Runtime](runtime.md)
  describe the trade-off.

## Names and availability

Crate and organization name availability was checked on 2026-12-29. The check is historical context
for the naming decision, not a guarantee of any future registry state. See [Crates](crates.md).
