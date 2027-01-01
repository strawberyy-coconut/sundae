//! `/about` — embedded asset contrast page.

use sundae::widget::{button, column, container, text};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;

/// Embedded at compile time with `include_str!`; no sidecar lookup is needed.
const ABOUT_TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/about.txt"));

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    BackToOverview,
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page, Cmd::none())
    }

    pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::BackToOverview => Cmd::push(Route::OverviewPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(_page: &Page) -> View<Message> {
        let mut children: Vec<View<Message>> = vec![text("About Ledger").size(22).into()];
        for line in ABOUT_TEXT.lines() {
            children.push(text(line.to_owned()).into());
        }
        let back: View<Message> = button(text("Back to overview"))
            .on_press(Message::BackToOverview)
            .into();
        children.push(back);
        container(column(children).spacing(8)).padding(16).into()
    }
}
