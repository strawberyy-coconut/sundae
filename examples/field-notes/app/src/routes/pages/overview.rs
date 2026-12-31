//! `/` — overview page.

use sundae::widget::{button, column, container, row, text};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    OpenLibrary,
    AddStarterNote,
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page, Cmd::none())
    }

    pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::OpenLibrary => Cmd::push(Route::LibraryPage),
            Message::AddStarterNote => Cmd::send(crate::routes::state::Message::Add {
                title: "A note from the overview page".to_owned(),
            }),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(_page: &Page, notebook: state::View<'_>) -> View<Message> {
        let intro: View<Message> = text(
        "A tiny notebook shared by the native and web hosts. Notes live in app-owned shared state.",
    )
    .into();
        let state: View<Message> = text(format!(
            "Notebook: {} notes, {} pinned.",
            notebook.total(),
            notebook.pinned()
        ))
        .into();

        let mut children = vec![intro, state];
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
}
