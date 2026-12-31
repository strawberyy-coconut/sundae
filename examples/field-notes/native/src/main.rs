//! Native host for Field Notes.
//!
//! The host lives in the downstream `sundae-vanilla-driver` crate; this file
//! only names the generated `App` and the window configuration.

use field_notes_app::routes;

fn main() -> sundae_vanilla_driver::iced::Result {
    sundae_vanilla_driver::run_app::<routes::App>(sundae_vanilla_driver::WindowConfig::new(
        "Field Notes",
    ))
}
