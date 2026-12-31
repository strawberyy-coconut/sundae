//! `/tasks` — task list page.

use sundae::widget::{button, column, container, row, text, text_input};
use sundae::{Cmd, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::tasks;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub draft: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    DraftChanged(String),
    Submit,
    Open(u64),
    Toggle(u64),
    Remove(u64),
}

pub fn init() -> (Page, Cmd<Message>) {
    (Page::default(), Cmd::none())
}

pub fn update(page: &mut Page, message: Message) -> Cmd<Message> {
    match message {
        Message::DraftChanged(value) => {
            page.draft = value;
            Cmd::none()
        }
        Message::Submit => {
            let title = page.draft.trim().to_owned();
            if title.is_empty() {
                return Cmd::none();
            }
            page.draft.clear();
            Cmd::send(tasks::Message::Add(title))
        }
        Message::Open(id) => Cmd::push(Route::DetailPage { id }),
        Message::Toggle(id) => Cmd::send(tasks::Message::Toggle(id)),
        Message::Remove(id) => Cmd::send(tasks::Message::Remove(id)),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(page: &Page, tasks: tasks::View<'_>) -> View<Message> {
    let input: View<Message> = text_input("New task…", &page.draft)
        .on_input(Message::DraftChanged)
        .on_submit(Message::Submit)
        .into();
    let add: View<Message> = button(text("Add")).on_press(Message::Submit).into();
    let mut children: Vec<View<Message>> = vec![row([input, add]).spacing(8).into()];

    if tasks.tasks().is_empty() {
        children.push(text("No tasks yet.").into());
    }
    for task in tasks.tasks() {
        let marker = if task.done { "[x]" } else { "[ ]" };
        let title: View<Message> = text(format!("#{} {marker} {}", task.id, task.title)).into();
        let open: View<Message> = button(text("Open")).on_press(Message::Open(task.id)).into();
        let toggle: View<Message> = button(text(if task.done { "Undo" } else { "Done" }))
            .on_press(Message::Toggle(task.id))
            .into();
        let remove: View<Message> = button(text("Remove"))
            .on_press(Message::Remove(task.id))
            .into();
        children.push(row([title, open, toggle, remove]).spacing(8).into());
    }

    container(column(children).spacing(8)).padding(16).into()
}
