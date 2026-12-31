//! Native host for Field Notes.
//!
//! The host lives in the downstream `sundae-vanilla-target` crate; this file
//! only names the generated `App` and the window configuration.

use field_notes_app::routes;

fn main() -> sundae_vanilla_target::iced::Result {
    sundae_vanilla_target::run_app::<routes::App>(sundae_vanilla_target::WindowConfig::new(
        "Field Notes",
    ))
}
