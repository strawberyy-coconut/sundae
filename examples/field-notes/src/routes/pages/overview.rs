//! `/` — overview page.

use sundae::widget::{button, column, container, row, text};
use sundae::{Capabilities, Cmd, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::notebook;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub mounted_at_millis: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    OpenLibrary,
    AddStarterNote,
}

/// `init` receives extracted inputs. `Capabilities` comes from the target
/// and is the only way this page can read the clock.
pub fn init(capabilities: Capabilities) -> (Page, Cmd<Message>) {
    (
        Page {
            mounted_at_millis: capabilities.clock().now_millis(),
        },
        Cmd::none(),
    )
}

pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
    match message {
        Message::OpenLibrary => Cmd::push(Route::LibraryPage),
        Message::AddStarterNote => Cmd::send(notebook::Message::Add {
            title: "A note from the overview page".to_owned(),
        }),
    }
}

pub fn subscriptions(_page: &Page) -> Subscription<Message> {
    Subscription::none()
}

pub fn view(page: &Page, notebook: notebook::View<'_>) -> View<Message> {
    let intro: View<Message> = text(
        "A tiny notebook shared by the native and web hosts. Notes persist through the target's storage capability.",
    )
    .into();
    let clock: View<Message> = text(format!(
        "This page mounted at {} ms on the target clock.",
        page.mounted_at_millis
    ))
    .into();
    let state: View<Message> = text(if notebook.loaded() {
        format!(
            "Notebook loaded: {} notes, {} pinned.",
            notebook.total(),
            notebook.pinned()
        )
    } else {
        "Loading stored notes…".to_owned()
    })
    .into();

    let mut children = vec![intro, clock, state];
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

    container(column(children).spacing(8)).padding(16).into()
}
