//! `/tasks/{id}` — task detail page, showing typed path capture.

use sundae::widget::{button, column, container, row, text};
use sundae::{Cmd, Path, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::tasks;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Toggle,
    Remove,
    Back,
}

pub fn init(id: Path<u64>) -> (Page, Cmd<Message>) {
    (Page { id: *id.get() }, Cmd::none())
}

pub fn update(page: &mut Page, message: Message) -> Cmd<Message> {
    match message {
        Message::Toggle => Cmd::send(tasks::Message::Toggle(page.id)),
        Message::Remove => Cmd::batch([
            Cmd::send(tasks::Message::Remove(page.id)),
            Cmd::push(Route::ListPage),
        ]),
        Message::Back => Cmd::push(Route::ListPage),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(page: &Page, tasks: tasks::View<'_>) -> View<Message> {
    let Some(task) = tasks.task(page.id) else {
        let missing: View<Message> = text(format!("Task #{} does not exist.", page.id)).into();
        let back: View<Message> = button(text("Back to tasks")).on_press(Message::Back).into();
        return container(column([missing, back]).spacing(8))
            .padding(16)
            .into();
    };

    let title: View<Message> = text(task.title.clone()).into();
    let status: View<Message> = text(if task.done { "Done" } else { "Not done" }).into();
    let toggle: View<Message> = button(text(if task.done { "Undo" } else { "Mark done" }))
        .on_press(Message::Toggle)
        .into();
    let remove: View<Message> = button(text("Remove")).on_press(Message::Remove).into();
    let back: View<Message> = button(text("Back")).on_press(Message::Back).into();

    container(column([title, status, row([toggle, remove, back]).spacing(8).into()]).spacing(8))
        .padding(16)
        .into()
}
