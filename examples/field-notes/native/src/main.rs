//! Native host for Field Notes.
//!
//! The host lives in the downstream `sundae-vanilla-driver` crate; this file
//! only names the generated `App` and the window configuration.

use field_notes_app::routes;
use sundae_vanilla_driver::{WindowConfig, iced};

fn main() -> iced::Result {
    sundae_vanilla_driver::run_app::<routes::App>(
        WindowConfig::new("Field Notes")
            .with_font(include_bytes!("../../app/assets/NoteSans.ttf"))
            .with_default_font(iced::Font::with_name("Cantarell")),
    )
}
