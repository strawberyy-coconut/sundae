//! `/about` — embedded asset contrast page.
//!
//! Validation focus: this image is compiled into the wasm module with
//! `include_bytes!` instead of being fetched at runtime. It proves the embedded
//! path works without any asset pipeline or path convention, in contrast to the
//! fetched stamp on the wall.

use sundae::widget::image::Handle;
use sundae::widget::{button, column, container, image, text};
use sundae::{Length, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;

/// Compiled into the binary; no filesystem or fetch lookup is involved.
const BADGE_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/badge.png"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    badge: Handle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    BackToWall,
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (
            Page {
                badge: Handle::from_bytes(BADGE_PNG),
            },
            Cmd::none(),
        )
    }

    pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::BackToWall => Cmd::push(Route::WallPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page) -> View<Message> {
        let badge: View<Message> = image(page.badge.clone())
            .width(Length::Fixed(64.0))
            .height(Length::Fixed(64.0))
            .into();
        let about: View<Message> = text(
            "This badge is embedded with include_bytes!. No fetch, no root-absolute URL, and no static server entry is needed for it. The wall's stamp is fetched at runtime from /assets/stamp.png instead.",
        )
        .into();
        let back: View<Message> = button(text("Back to wall"))
            .on_press(Message::BackToWall)
            .into();
        container(column([text("About Guestbook").size(22).into(), badge, about, back]).spacing(8))
            .padding(16)
            .into()
    }
}
