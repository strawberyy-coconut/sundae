//! Web launcher for Guestbook.
//!
//! The host lives in the downstream `sundae-web-driver` crate; this file only
//! starts the generated `App` in the browser canvas with the app-owned font
//! registered. Building this crate for the host is a no-op so the workspace
//! still checks as a whole.

fn main() {}

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    use guestbook_app::routes;
    use sundae_web_driver::{WebConfig, iced};

    #[sundae_web_driver::wasm_bindgen(start)]
    pub fn start() {
        let _ = sundae_web_driver::run_app::<routes::App>(
            WebConfig::new()
                .with_font(include_bytes!("../../app/assets/GuestbookSans.ttf"))
                .with_default_font(iced::Font::with_name("Cantarell")),
        );
    }
}
