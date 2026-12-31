//! Platform entrypoints for Field Notes.
//!
//! Both platform hosts live in the target crates; this file only names the
//! generated `App` and the window configuration.

use field_notes::routes;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> sundae_vanilla_target::iced::Result {
    sundae_vanilla_target::run_app::<routes::App>(sundae_vanilla_target::WindowConfig::new(
        "Field Notes",
    ))
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
#[sundae_web_target::wasm_bindgen(start)]
pub fn start() {
    let _ = sundae_web_target::run_app::<routes::App>();
}
