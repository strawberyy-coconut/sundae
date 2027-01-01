//! `/notes` — note list page.
//!
//! Validation focus: form state and validation errors live in the page, while
//! accepted notes are sent to the root state scope.

use sundae::widget::{button, column, container, row, text, text_input};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

/// Maximum accepted title length.
pub const MAX_TITLE_LEN: usize = 60;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub draft: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    DraftChanged(String),
    SubmitDraft,
    Open(u64),
    TogglePin(u64),
    Delete(u64),
}

/// Validate a draft title, returning the trimmed title or an error message.
pub fn validate_title(draft: &str) -> Result<String, String> {
    let title = draft.trim();
    if title.is_empty() {
        return Err("A note needs a title.".to_owned());
    }
    if title.chars().count() > MAX_TITLE_LEN {
        return Err(format!(
            "Titles must be {MAX_TITLE_LEN} characters or fewer."
        ));
    }
    Ok(title.to_owned())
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
                state.error = None;
                Cmd::none()
            }
            Message::SubmitDraft => match validate_title(&state.draft) {
                Ok(title) => {
                    state.draft.clear();
                    state.error = None;
                    Cmd::send(crate::routes::state::Message::Add { title })
                }
                Err(error) => {
                    state.error = Some(error);
                    Cmd::none()
                }
            },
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
            text("Add a note above, then open it to pin or delete it. Empty or overlong titles show a validation error here instead of reaching shared state.").into(),
            row([input, add]).spacing(8).into(),
        ];

        if let Some(error) = &page.error {
            children.push(text(format!("Validation error: {error}")).into());
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_overlong_titles_are_rejected() {
        assert!(validate_title("   ").is_err());
        assert!(validate_title(&"x".repeat(MAX_TITLE_LEN + 1)).is_err());
        assert_eq!(validate_title("  hello  ").unwrap(), "hello");
    }
}
