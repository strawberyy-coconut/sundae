//! `/notes/{id}` — note detail page.

use sundae::{
    Capabilities, ClipboardError, Cmd, Path, Subscription, Task, Theme, View, button, card,
    column, row, text,
};

use crate::routes::Route;
use crate::routes::domains::notebook;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: u64,
    pub copied: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    CopyTitle,
    Copied(Result<(), ClipboardError>),
    TogglePin,
    Delete,
    Back,
}

/// The `{id}` capture in `/notes/{id}` is parsed into `u64` and injected
/// as `Path<u64>`.
pub fn init(id: Path<u64>) -> (Page, Cmd<Message>) {
    (
        Page {
            id: *id.get(),
            copied: None,
        },
        Cmd::none(),
    )
}

pub fn update(
    state: &mut Page,
    message: Message,
    notebook: notebook::View<'_>,
    capabilities: Capabilities,
) -> Cmd<Message> {
    match message {
        Message::CopyTitle => {
            let Some(entry) = notebook.entry(state.id) else {
                return Cmd::none();
            };
            let title = entry.title.clone();
            let clipboard = capabilities.clipboard();
            Cmd::task(Task::future(async move {
                let result = clipboard.write_text(title).await;
                Message::Copied(result)
            }))
        }
        Message::Copied(result) => {
            state.copied = Some(result.is_ok());
            Cmd::none()
        }
        Message::TogglePin => Cmd::send(notebook::Message::TogglePin(state.id)),
        Message::Delete => Cmd::batch([
            Cmd::send(notebook::Message::Delete(state.id)),
            Cmd::push(Route::LibraryPage),
        ]),
        Message::Back => Cmd::push(Route::LibraryPage),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(page: &Page, notebook: notebook::View<'_>) -> View<Message> {
    let theme = Theme::light();

    let Some(entry) = notebook.entry(page.id) else {
        let missing: View<Message> =
            text(&theme, format!("Note #{} is not in the notebook.", page.id)).into();
        let back: View<Message> = button(&theme, text(&theme, "Back to notes"))
            .on_press(Message::Back)
            .into();
        return card(&theme, column([missing, back]).spacing(theme.spacing.sm)).into();
    };

    let meta: View<Message> = text(
        &theme,
        format!(
            "Note #{} · {}",
            entry.id,
            if entry.pinned { "pinned" } else { "not pinned" }
        ),
    )
    .into();
    let title: View<Message> = text(&theme, entry.title.clone()).into();

    let copy: View<Message> = button(&theme, text(&theme, "Copy title"))
        .on_press(Message::CopyTitle)
        .into();
    let pin: View<Message> = button(
        &theme,
        text(&theme, if entry.pinned { "Unpin" } else { "Pin" }),
    )
    .on_press(Message::TogglePin)
    .into();
    let delete: View<Message> = button(&theme, text(&theme, "Delete"))
        .on_press(Message::Delete)
        .into();
    let back: View<Message> = button(&theme, text(&theme, "Back"))
        .on_press(Message::Back)
        .into();

    let mut children: Vec<View<Message>> = vec![
        meta,
        title,
        row([copy, pin, delete, back])
            .spacing(theme.spacing.sm)
            .into(),
    ];

    if let Some(copied) = page.copied {
        let status = if copied {
            "Title copied to the clipboard."
        } else {
            "Clipboard write failed."
        };
        children.push(text(&theme, status).into());
    }

    card(&theme, column(children).spacing(theme.spacing.sm)).into()
}
