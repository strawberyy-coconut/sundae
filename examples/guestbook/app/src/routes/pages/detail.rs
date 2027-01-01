//! `/messages/{id}` — message detail page.
//!
//! Validation focus: a typed path capture and a direct deep link. Reloading
//! the browser on this URL must land on the same message through the host's
//! single-page-application fallback.

use sundae::widget::{button, column, container, text};
use sundae::{Path, RouteInfo, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    BackToWall,
}

#[sundae::page]
impl Page {
    pub fn init(id: Path<u64>) -> (Page, Cmd<Message>) {
        (
            Page { id: *id.get() },
            Cmd::send(state::Message::EnsureLoaded),
        )
    }

    pub fn update(_page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::BackToWall => Cmd::push(Route::WallPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, info: RouteInfo<'_>, session: state::View<'_>) -> View<Message> {
        let mut children: Vec<View<Message>> = vec![
            text(format!("Message #{}", page.id)).size(22).into(),
            text(format!("Location: {}", info.path)).into(),
        ];

        match session.entry(page.id) {
            Some(entry) => {
                children.push(text(format!("From {}:", entry.author)).into());
                children.push(text(entry.text.clone()).into());
                children.push(
                    text(if entry.local {
                        "Origin: posted in this session"
                    } else {
                        "Origin: fetched /assets/messages.json"
                    })
                    .into(),
                );
            }
            None => {
                children.push(
                    text(format!(
                        "No entry #{} is loaded yet (seed status: {}).",
                        page.id,
                        session.load_label()
                    ))
                    .into(),
                );
            }
        }

        let back: View<Message> = button(text("Back to wall"))
            .on_press(Message::BackToWall)
            .into();
        children.push(back);
        container(column(children).spacing(8)).padding(16).into()
    }
}
