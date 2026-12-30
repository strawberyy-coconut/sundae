//! Field Notes: the whole application model.
//!
//! The app is split by role under this module:
//!
//! - `domains::notebook` owns shared state and persistence.
//! - `layouts::shell` is the persistent frame around every page.
//! - `pages::{overview, library, reader, about}` are the route pages.
//! - `Shared` combines app-wide domain state for `routes!`.
//! - The `sundae::routes!` table at the bottom wires everything together.

#![allow(dead_code)]

pub mod domains;
pub mod layouts;
pub mod pages;

use layouts::shell;
use pages::{about, library, overview, reader};

/// App-wide state. The `routes!` macro expects each `domain field = module;`
/// declaration to match a field of this type name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub notebook: domains::notebook::State,
}

// The route table. This macro validates the topology and generates `Route`,
// `App`, `AppMessage`, the layout/page message wrappers, subscription
// plumbing, and the `App::view` outlet glue used by `main.rs`.
sundae::routes! {
    shared = Shared;
    domain notebook = domains::notebook;

    layout shell::Shell {
        "/" => overview::Page,
        "/notes" => library::Page,
        "/notes/{id}" params { id: u64 } => reader::Page,
        "/about" => about::Page,
    }
}
