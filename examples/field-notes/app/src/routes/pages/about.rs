//! `/about` — static page.

use sundae::widget::{button, column, container, text};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;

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

    pub fn update(_state: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::BackToOverview => Cmd::push(Route::OverviewPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(_page: &Page) -> View<Message> {
        let about: View<Message> = text(
        "Field Notes exercises Sundae's route tree, a shared domain, layout navigation, typed path captures, extractors, and owner-scoped commands.",
    )
    .into();
        let back: View<Message> = button(text("Back to overview"))
            .on_press(Message::BackToOverview)
            .into();
        container(column([about, back]).spacing(8))
            .padding(16)
            .into()
    }
}
