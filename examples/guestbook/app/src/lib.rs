//! Guestbook: the web-only validation application model.
//!
//! The app crate owns its platform I/O behind a `cfg`-selected module
//! ([`platform`]) and depends only on the `sundae` facade. The web launcher
//! crate supplies the wasm build and hosting document; the only driver in the
//! workspace it touches is `sundae-web-driver`.
//!
//! Validation focus: browser history back/forward, direct deep links and
//! reloads, query/fragment round-tripping, guard redirects, fetched static
//! assets, an embedded contrast asset, and page-owned async results that must
//! be dropped after navigating away.

pub mod platform;
pub mod routes;
