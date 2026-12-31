//! `/notes` — note list page.

use sundae::widget::{button, column, container, row, text, text_input};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub draft: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    DraftChanged(String),
    SubmitDraft,
    Open(u64),
    TogglePin(u64),
    Delete(u64),
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page::default(), Cmd::none())
    }

    pub fn update(state: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::DraftChanged(value) => {
                state.draft = value;
                Cmd::none()
            }
            Message::SubmitDraft => {
                let title = state.draft.trim().to_owned();
                if title.is_empty() {
                    return Cmd::none();
                }
                state.draft.clear();
                Cmd::send(crate::routes::state::Message::Add { title })
            }
            Message::Open(id) => Cmd::push(Route::ReaderPage { id }),
            Message::TogglePin(id) => Cmd::send(crate::routes::state::Message::TogglePin(id)),
            Message::Delete(id) => Cmd::send(crate::routes::state::Message::Delete(id)),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, notebook: state::View<'_>) -> View<Message> {
        let input: View<Message> = text_input("Write a note title…", &page.draft)
            .on_input(Message::DraftChanged)
            .on_submit(Message::SubmitDraft)
            .into();
        let add: View<Message> = button(text("Add note"))
            .on_press(Message::SubmitDraft)
            .into();

        let mut children: Vec<View<Message>> = vec![
            text("Add a note above, then open it to pin or delete it.").into(),
            row([input, add]).spacing(8).into(),
        ];

        if notebook.entries().is_empty() {
            children.push(text("No notes in the notebook yet.").into());
        }

        for entry in notebook.entries() {
            let marker = if entry.pinned { "★" } else { "☆" };
            let title: View<Message> =
                text(format!("#{} {marker} {}", entry.id, entry.title)).into();
            let open: View<Message> = button(text("Open"))
                .on_press(Message::Open(entry.id))
                .into();
            let pin: View<Message> = button(text(if entry.pinned { "Unpin" } else { "Pin" }))
                .on_press(Message::TogglePin(entry.id))
                .into();
            let delete: View<Message> = button(text("Delete"))
                .on_press(Message::Delete(entry.id))
                .into();
            children.push(row([title, open, pin, delete]).spacing(8).into());
        }

        if let Some(notice) = notebook.notice() {
            children.push(text(notice.to_owned()).into());
        }

        container(column(children).spacing(8)).padding(16).into()
    }
}
