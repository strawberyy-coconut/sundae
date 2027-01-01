//! `/` — overview page.
//!
//! Validation focus: an app-owned sidecar asset loaded at runtime and a
//! page-owned subscription (the one-second ticker) that stops when the page
//! unmounts.

use sundae::widget::{button, column, container, row, text};
use sundae::{Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    welcome: String,
    welcome_source: String,
    welcome_error: Option<String>,
    seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    OpenEntries,
    Tick(u64),
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        let (welcome, welcome_source, welcome_error) = match crate::assets::load_welcome() {
            Ok((path, text)) => (text.trim().to_owned(), path.display().to_string(), None),
            Err(error) => {
                eprintln!("ledger: {error}");
                (String::new(), String::new(), Some(error))
            }
        };
        (
            Page {
                welcome,
                welcome_source,
                welcome_error,
                seconds: 0,
            },
            Cmd::none(),
        )
    }

    pub fn update(page: &mut Page, message: Message) -> Cmd<Message> {
        match message {
            Message::OpenEntries => Cmd::push(Route::EntriesPage),
            Message::Tick(seconds) => {
                page.seconds = seconds;
                Cmd::none()
            }
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        // Page-owned subscription: it exists only while this page instance is
        // mounted. Leaving Overview drops the receiver, the ticker thread's
        // next send fails, and the thread exits.
        Subscription::run_with((), |_| crate::ticker::seconds()).map(Message::Tick)
    }

    pub fn view(page: &Page, ledger: state::View<'_>) -> View<Message> {
        let intro: View<Message> = text(
            "Ledger is the custom-driver validation app. The host loop, Config, and persisted History live in the ledger-driver crate under examples/ledger/driver; this app crate depends on sundae and that driver.",
        )
        .into();

        let mut children: Vec<View<Message>> = vec![intro];
        match &page.welcome_error {
            Some(error) => {
                children.push(text(format!("Asset error: {error}")).into());
            }
            None => {
                children.push(text(format!("Sidecar asset: {}", page.welcome)).into());
                children.push(text(format!("Loaded from: {}", page.welcome_source)).into());
            }
        }

        children.push(
            text(format!(
                "Totals: {} entries · total {} · outstanding {}",
                ledger.entries().len(),
                state::format_cents(ledger.total_cents()),
                state::format_cents(ledger.outstanding_cents())
            ))
            .into(),
        );
        children.push(
            text(format!(
                "Page-owned subscription tick: {}s (leave and return to watch it reset).",
                page.seconds
            ))
            .into(),
        );

        let open: View<Message> = button(text("Open entries"))
            .on_press(Message::OpenEntries)
            .into();
        children.push(row([open]).spacing(8).into());

        container(column(children).spacing(8)).padding(16).into()
    }
}
