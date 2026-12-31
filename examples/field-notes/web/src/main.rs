//! Web host for Field Notes.
//!
//! The host lives in the downstream `sundae-web-driver` crate; this file only
//! starts the generated `App` in the browser canvas. Building this crate for
//! the host is a no-op so the example workspace still checks as a whole.

fn main() {}

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    use field_notes_app::routes;

    #[sundae_web_driver::wasm_bindgen(start)]
    pub fn start() {
        let _ = sundae_web_driver::run_app::<routes::App>();
    }
}
