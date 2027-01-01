//! Ledger's complete route table.

pub mod layouts;
pub mod pages;
pub mod state;

use layouts::shell;
use pages::{about, entries, entry, overview};

sundae::routes! {
    root state {
        layout shell::Shell {
            "/" => overview::Page,
            "/entries" => entries::Page,
            "/entries/{id}" (id: u64) => entry::Page,
            "/about" => about::Page,
        }
    }
}
