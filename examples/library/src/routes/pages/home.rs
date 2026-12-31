//! `/` — home page.

use sundae::widget::{button, column, container, row, text};
use sundae::{Cmd, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::tasks;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    OpenList,
    AddSample,
}

pub fn init() -> (Page, Cmd<Message>) {
    (Page, Cmd::none())
}

pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
    match message {
        Message::OpenList => Cmd::push(Route::ListPage),
        Message::AddSample => Cmd::send(tasks::Message::Add("Added from the home page".to_owned())),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(_page: &Page, tasks: tasks::View<'_>) -> View<Message> {
    let intro: View<Message> =
        text("This app is hosted by a plain iced main: no target crate, no CLI, no bundler.")
            .into();
    let summary: View<Message> = text(format!(
        "{} tasks in shared state, {} done.",
        tasks.total(),
        tasks.done()
    ))
    .into();
    let open: View<Message> = button(text("Open the task list"))
        .on_press(Message::OpenList)
        .into();
    let add: View<Message> = button(text("Add a sample task"))
        .on_press(Message::AddSample)
        .into();
    container(column([intro, summary, row([open, add]).spacing(8).into()]).spacing(8))
        .padding(16)
        .into()
}
