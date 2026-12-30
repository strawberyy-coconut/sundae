//! `/notes` — note list page.

use sundae::{Cmd, Subscription, Theme, View, button, card, column, row, text, text_input};

use crate::routes::Route;
use crate::routes::domains::notebook;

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
            Cmd::send(notebook::Message::Add { title })
        }
        Message::Open(id) => Cmd::push(Route::ReaderPage { id }),
        Message::TogglePin(id) => Cmd::send(notebook::Message::TogglePin(id)),
        Message::Delete(id) => Cmd::send(notebook::Message::Delete(id)),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(page: &Page, notebook: notebook::View<'_>) -> View<Message> {
    let theme = Theme::light();
    let input: View<Message> = text_input(&theme, "Write a note title…", page.draft.clone())
        .on_input(Message::DraftChanged)
        .on_submit(Message::SubmitDraft)
        .into();
    let add: View<Message> = button(&theme, text(&theme, "Add note"))
        .on_press(Message::SubmitDraft)
        .into();

    let mut children: Vec<View<Message>> = vec![
        text(
            &theme,
            "Add a note above, then open it to pin, copy, or delete it.",
        )
        .into(),
        row([input, add]).spacing(theme.spacing.sm).into(),
    ];

    if notebook.entries().is_empty() {
        children.push(text(&theme, "No notes in the notebook yet.").into());
    }

    for entry in notebook.entries() {
        let marker = if entry.pinned { "★" } else { "☆" };
        let title: View<Message> =
            text(&theme, format!("#{} {marker} {}", entry.id, entry.title)).into();
        let open: View<Message> = button(&theme, text(&theme, "Open"))
            .on_press(Message::Open(entry.id))
            .into();
        let pin: View<Message> = button(
            &theme,
            text(&theme, if entry.pinned { "Unpin" } else { "Pin" }),
        )
        .on_press(Message::TogglePin(entry.id))
        .into();
        let delete: View<Message> = button(&theme, text(&theme, "Delete"))
            .on_press(Message::Delete(entry.id))
            .into();
        children.push(
            row([title, open, pin, delete])
                .spacing(theme.spacing.sm)
                .into(),
        );
    }

    if let Some(notice) = notebook.notice() {
        children.push(text(&theme, notice.to_owned()).into());
    }

    card(&theme, column(children).spacing(theme.spacing.sm)).into()
}
