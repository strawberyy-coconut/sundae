//! Web launcher for Guestbook.
//!
//! Built for wasm, this starts the generated `App` in the browser canvas with
//! the app-owned font registered. The host build is a no-op so the crate still
//! checks and tests as a whole; the app-owned axum server lives in the
//! `guestbook-server` crate.

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    use guestbook_app::routes;
    use sundae_web_driver::{WebConfig, iced};

    #[sundae_web_driver::wasm_bindgen(start)]
    pub fn start() {
        let _ = sundae_web_driver::run_app::<routes::App>(
            WebConfig::new()
                .with_font(include_bytes!("../assets/GuestbookSans.ttf"))
                .with_default_font(iced::Font::with_name("Cantarell")),
        );
    }
}

fn main() {}
