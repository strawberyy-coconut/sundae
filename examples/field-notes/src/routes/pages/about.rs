//! `/about` — static page.

use sundae::{Cmd, Subscription, Theme, View, button, card, column, text};

use crate::routes::Route;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    BackToOverview,
}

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
    let theme = Theme::light();
    let about: View<Message> = text(
        &theme,
        "Field Notes exercises Sundae's route tree, a shared domain, layout navigation, typed path captures, capabilities, and owner-scoped tasks.",
    )
    .into();
    let back: View<Message> = button(&theme, text(&theme, "Back to overview"))
        .on_press(Message::BackToOverview)
        .into();
    card(&theme, column([about, back]).spacing(theme.spacing.sm)).into()
}
