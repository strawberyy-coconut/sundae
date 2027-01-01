//! `/` — overview page.
//!
//! Validation focus: a sidecar file loaded from disk at runtime, plus a
//! page-owned slow task whose result must be discarded if the page is left
//! before the task finishes.

use std::time::Duration;

use sundae::widget::{button, column, container, row, text};
use sundae::{Subscription, Task, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    welcome: String,
    welcome_source: String,
    welcome_error: Option<String>,
    slow_pending: bool,
    slow_result: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    OpenLibrary,
    AddStarterNote,
    StartSlowCheck,
    SlowCheckFinished(String),
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        let (welcome, welcome_source, welcome_error) = match crate::assets::load_welcome() {
            Ok((path, text)) => (text.trim().to_owned(), path.display().to_string(), None),
            Err(error) => {
                eprintln!("field-notes: {error}");
                (String::new(), String::new(), Some(error))
            }
        };
        (
            Page {
                welcome,
                welcome_source,
                welcome_error,
                slow_pending: false,
                slow_result: None,
            },
            Cmd::none(),
        )
    }

    pub fn update(page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::OpenLibrary => Cmd::push(Route::LibraryPage),
            Message::AddStarterNote => Cmd::send(crate::routes::state::Message::Add {
                title: "A note from the overview page".to_owned(),
            }),
            Message::StartSlowCheck => {
                if page.slow_pending {
                    return Cmd::none();
                }
                page.slow_pending = true;
                page.slow_result = None;
                // Page-owned task: the result is addressed to this page instance.
                // Navigating away unmounts the page and the router drops the late
                // result instead of delivering it to a newer Overview instance.
                //
                // The timer runs on its own thread and reports through a
                // oneshot channel, so the iced executor thread is never blocked.
                Cmd::task(Task::future(async {
                    let (sender, receiver) = futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(1500));
                        let _ = sender.send(
                            "Slow check finished while Overview was still mounted.".to_owned(),
                        );
                    });
                    let result = receiver.await.unwrap_or_else(|_| {
                        "Slow check finished, but the timer was cancelled.".to_owned()
                    });
                    Message::SlowCheckFinished(result)
                }))
            }
            Message::SlowCheckFinished(result) => {
                page.slow_pending = false;
                page.slow_result = Some(result);
                Cmd::none()
            }
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, notebook: state::View<'_>) -> View<Message> {
        let intro: View<Message> = text(
            "A tiny notebook for the native driver. Notes live in app-owned shared state; the line below is read from an app-owned sidecar file.",
        )
        .into();
        let state_line: View<Message> = text(format!(
            "Notebook: {} notes, {} pinned.",
            notebook.total(),
            notebook.pinned()
        ))
        .into();

        let mut children = vec![intro];
        match &page.welcome_error {
            Some(error) => {
                children.push(text(format!("Asset error: {error}")).into());
            }
            None => {
                children.push(text(format!("Sidecar asset: {}", page.welcome)).into());
                children.push(text(format!("Loaded from: {}", page.welcome_source)).into());
            }
        }
        children.push(state_line);
        if let Some(notice) = notebook.notice() {
            let notice: View<Message> = text(notice.to_owned()).into();
            children.push(notice);
        }

        let open: View<Message> = button(text("Open the notebook"))
            .on_press(Message::OpenLibrary)
            .into();
        let add: View<Message> = button(text("Add a starter note"))
            .on_press(Message::AddStarterNote)
            .into();
        children.push(row([open, add]).spacing(8).into());

        let slow: View<Message> = if page.slow_pending {
            text("Slow check running… leave this page to see the result get discarded.").into()
        } else {
            button(text("Start 1.5s slow check"))
                .on_press(Message::StartSlowCheck)
                .into()
        };
        let slow_hint: View<Message> = text(
            "The slow check is a page-owned task. Navigate to About before it finishes and the late result is dropped; return to Overview and no result appears.",
        )
        .into();
        children.push(slow);
        children.push(slow_hint);
        if let Some(result) = &page.slow_result {
            children.push(text(result.clone()).into());
        }

        container(column(children).spacing(8)).padding(16).into()
    }
}
