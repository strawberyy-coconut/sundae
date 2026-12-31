//! Reading list: a Sundae route tree hosted by an ordinary iced application.
//!
//! This example depends only on the `sundae` library facade and `iced`; no
//! delivery target or CLI crate is involved.

#![allow(dead_code)]

pub mod domains;
pub mod layouts;
pub mod pages;

use layouts::shell;
use pages::{detail, home, list};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub tasks: domains::tasks::State,
}

sundae::routes! {
    shared = Shared;
    domain tasks = domains::tasks;

    layout shell::Shell {
        "/" => home::Page,
        "/tasks" => list::Page,
        "/tasks/{id}" params { id: u64 } => detail::Page,
    }
}
