//! Platform entrypoints for Field Notes.
//!
//! Both platform hosts (`sundae_vanilla_target::run_app` and `sundae_web_target::run_app`)
//! live in the target crates. This file only names the generated `App`.

mod routes;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> sundae_vanilla_target::iced::Result {
    sundae_vanilla_target::run_app::<routes::App>()
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
#[sundae_web_target::wasm_bindgen(start)]
pub fn start() {
    let _ = sundae_web_target::run_app::<routes::App>();
}
