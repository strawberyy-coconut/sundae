//! `/notes/{id}` — note detail page.

use sundae::widget::{button, column, container, row, text};
use sundae::{Path, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    TogglePin,
    Delete,
    Back,
}

/// The `{id}` capture in `/notes/{id}` is parsed into `u64` and injected
/// as `Path<u64>`.
#[sundae::page]
impl Page {
    pub fn init(id: Path<u64>) -> (Page, Cmd<Message>) {
        (Page { id: *id.get() }, Cmd::none())
    }

    pub fn update(state: &mut Page, message: Message, _notebook: state::View<'_>) -> Cmd<Message> {
        match message {
            Message::TogglePin => Cmd::send(crate::routes::state::Message::TogglePin(state.id)),
            Message::Delete => Cmd::batch([
                Cmd::send(crate::routes::state::Message::Delete(state.id)),
                Cmd::push(Route::LibraryPage),
            ]),
            Message::Back => Cmd::push(Route::LibraryPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, notebook: state::View<'_>) -> View<Message> {
        let Some(entry) = notebook.entry(page.id) else {
            let missing: View<Message> =
                text(format!("Note #{} is not in the notebook.", page.id)).into();
            let back: View<Message> = button(text("Back to notes")).on_press(Message::Back).into();
            return container(column([missing, back]).spacing(8))
                .padding(16)
                .into();
        };

        let meta: View<Message> = text(format!(
            "Note #{} · {}",
            entry.id,
            if entry.pinned { "pinned" } else { "not pinned" }
        ))
        .into();
        let title: View<Message> = text(entry.title.clone()).into();

        let pin: View<Message> = button(text(if entry.pinned { "Unpin" } else { "Pin" }))
            .on_press(Message::TogglePin)
            .into();
        let delete: View<Message> = button(text("Delete")).on_press(Message::Delete).into();
        let back: View<Message> = button(text("Back")).on_press(Message::Back).into();

        container(column([meta, title, row([pin, delete, back]).spacing(8).into()]).spacing(8))
            .padding(16)
            .into()
    }
}
