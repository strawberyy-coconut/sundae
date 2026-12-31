//! Field Notes: the whole application model.
//!
//! The app is split by role under this module:
//!
//! - `domains::notebook` owns notebook state and persistence.
//! - `state` is the root shared-state scope composing the app's state and policy.
//! - `layouts::shell` is the persistent frame around every page.
//! - `pages::{overview, library, reader, about}` are the route pages.
//! - The `sundae::routes!` table at the bottom wires everything together.

#![allow(dead_code)]

pub mod domains;
pub mod layouts;
pub mod pages;
pub mod state;

use layouts::shell;
use pages::{about, library, overview, reader};

// The route table. This macro validates the topology and generates `Route`,
// `Cmd`, `App`, `AppMessage`, the layout/page message wrappers, subscription
// plumbing, and the `App::view` outlet glue used by `main.rs`.
sundae::routes! {
    root state {
        layout shell::Shell {
            "/" => overview::Page,
            "/notes" => library::Page,
            "/notes/{id}" (id: u64) => reader::Page,
            "/about" => about::Page,
        }
    }
}
