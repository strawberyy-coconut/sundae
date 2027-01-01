//! `/compose` — guarded message composer.
//!
//! Validation focus: a page-owned delayed fetch. Pressing "Preview" waits two
//! seconds and then fetches `/assets/messages.json`; navigating away before it
//! finishes unmounts this page instance and the router discards the late
//! result. Submitting sends the entry to the root state scope and then pushes
//! the wall route in the same command batch.

use sundae::widget::{button, column, container, row, text, text_input};
use sundae::{Subscription, Task, View};

use crate::platform;
use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub draft: String,
    pub validation: Option<String>,
    pub preview_pending: bool,
    pub preview: Option<String>,
    pub preview_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    DraftChanged(String),
    Submit,
    StartPreview,
    PreviewFinished(Result<String, String>),
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page::default(), Cmd::none())
    }

    pub fn update(page: &mut Page, message: Message, session: state::View<'_>) -> Cmd<Message> {
        match message {
            Message::DraftChanged(value) => {
                page.draft = value;
                page.validation = None;
                Cmd::none()
            }
            Message::Submit => {
                let body = page.draft.trim().to_owned();
                if body.is_empty() {
                    page.validation = Some("A message needs a body.".to_owned());
                    return Cmd::none();
                }
                let author = session.user().unwrap_or("guest").to_owned();
                page.draft.clear();
                page.validation = None;
                page.preview = None;
                page.preview_pending = false;
                Cmd::batch([
                    Cmd::send(state::Message::AddEntry { author, text: body }),
                    Cmd::push(Route::WallPage),
                ])
            }
            Message::StartPreview => {
                if page.preview_pending {
                    return Cmd::none();
                }
                page.preview_pending = true;
                page.preview = None;
                page.preview_error = None;
                // Page-owned task. Two seconds is long enough to press a nav
                // button in the shell before the result comes back.
                Cmd::task(Task::future(async {
                    platform::delay(2000).await;
                    match platform::fetch_bytes("/assets/messages.json").await {
                        Ok(bytes) => {
                            let preview: String =
                                String::from_utf8_lossy(&bytes).chars().take(160).collect();
                            Message::PreviewFinished(Ok(preview))
                        }
                        Err(error) => Message::PreviewFinished(Err(error)),
                    }
                }))
            }
            Message::PreviewFinished(result) => {
                page.preview_pending = false;
                match result {
                    Ok(preview) => page.preview = Some(preview),
                    Err(error) => page.preview_error = Some(error),
                }
                Cmd::none()
            }
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, session: state::View<'_>) -> View<Message> {
        let mut children: Vec<View<Message>> = vec![
            text("Write a message").size(22).into(),
            text(format!(
                "Posting as {}.",
                session.user().unwrap_or("guest (signed out)")
            ))
            .into(),
        ];

        let input: View<Message> = text_input("Say something…", &page.draft)
            .on_input(Message::DraftChanged)
            .on_submit(Message::Submit)
            .into();
        let post: View<Message> = button(text("Post to wall"))
            .on_press(Message::Submit)
            .into();
        children.push(row([input, post]).spacing(8).into());
        if let Some(validation) = &page.validation {
            children.push(text(format!("Validation error: {validation}")).into());
        }

        let preview_button: View<Message> = if page.preview_pending {
            text("Preview fetch pending (2s)… navigate away to drop it.").into()
        } else {
            button(text("Preview fetched seed (2s delay)"))
                .on_press(Message::StartPreview)
                .into()
        };
        children.push(preview_button);
        if let Some(preview) = &page.preview {
            children.push(text(format!("Preview: {preview}")).into());
        }
        if let Some(error) = &page.preview_error {
            children.push(text(format!("Preview failed: {error}")).into());
        }
        children.push(
            text("Unlike the wall load, this preview is page-owned: leave /compose before it finishes and the result is discarded.").into(),
        );

        container(column(children).spacing(8)).padding(16).into()
    }
}
