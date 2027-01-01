//! `/entries/{id}` — entry detail page.
//!
//! Validation focus: typed capture with `Path<u64>` and a direct CLI launch
//! location such as `/entries/2`.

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
    ToggleReimbursed,
    Remove,
    Back,
}

#[sundae::page]
impl Page {
    pub fn init(id: Path<u64>) -> (Page, Cmd<Message>) {
        (Page { id: *id.get() }, Cmd::none())
    }

    pub fn update(page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::ToggleReimbursed => {
                Cmd::send(crate::routes::state::Message::ToggleReimbursed(page.id))
            }
            Message::Remove => Cmd::batch([
                Cmd::send(crate::routes::state::Message::Remove(page.id)),
                Cmd::push(Route::EntriesPage),
            ]),
            Message::Back => Cmd::push(Route::EntriesPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, ledger: state::View<'_>) -> View<Message> {
        let mut children: Vec<View<Message>> =
            vec![text(format!("Entry #{}", page.id)).size(22).into()];

        match ledger.entry(page.id) {
            Some(entry) => {
                children.push(text(format!("Description: {}", entry.description)).into());
                children.push(
                    text(format!(
                        "Amount: {}",
                        state::format_cents(entry.amount_cents)
                    ))
                    .into(),
                );
                children.push(
                    text(format!(
                        "Status: {}",
                        if entry.reimbursed {
                            "reimbursed"
                        } else {
                            "outstanding"
                        }
                    ))
                    .into(),
                );
                let toggle: View<Message> = button(text(if entry.reimbursed {
                    "Mark outstanding"
                } else {
                    "Mark reimbursed"
                }))
                .on_press(Message::ToggleReimbursed)
                .into();
                let remove: View<Message> = button(text("Remove entry"))
                    .on_press(Message::Remove)
                    .into();
                children.push(row([toggle, remove]).spacing(8).into());
            }
            None => {
                children.push(text(format!("No entry #{} exists.", page.id)).into());
            }
        }

        let back: View<Message> = button(text("Back to entries"))
            .on_press(Message::Back)
            .into();
        children.push(back);
        container(column(children).spacing(8)).padding(16).into()
    }
}
