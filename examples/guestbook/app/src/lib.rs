//! Guestbook: the web-only validation application.
//!
//! This crate owns both the application model and its thin wasm launcher
//! (`src/main.rs`). It owns its platform I/O behind a `cfg`-selected module
//! ([`platform`]) and depends only on the `sundae` facade on the host; the wasm
//! target adds `sundae-web-driver`. The app-owned axum server that embeds the
//! built wasm bundle is the separate `guestbook-server` crate.
//!
//! Validation focus: browser history back/forward, direct deep links and
//! reloads, query/fragment round-tripping, guard redirects, fetched static
//! assets, an embedded contrast asset, and page-owned async results that must
//! be dropped after navigating away.

pub mod platform;
pub mod routes;
