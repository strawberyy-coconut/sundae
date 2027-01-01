//! The persistent root layout for Ledger.

use sundae::widget::{button, column, container, row, text};
use sundae::{LayoutOwner, Length, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell;

pub struct ShellView;

impl LayoutOwner for Shell {
    type Message = Message;
    type View<'a> = ShellView;

    fn view<'a>(_state: &'a Self) -> Self::View<'a> {
        ShellView
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Overview,
    Entries,
    About,
    Back,
    Forward,
}

#[sundae::layout]
impl Shell {
    pub fn init() -> (Shell, Cmd<Message>) {
        (Shell, Cmd::none())
    }

    pub fn update(_layout: &mut Shell, message: Message) -> Cmd<Message> {
        match message {
            Message::Overview => Cmd::push(Route::OverviewPage),
            Message::Entries => Cmd::push(Route::EntriesPage),
            Message::About => Cmd::push(Route::AboutPage),
            // Back/forward move the custom driver's persisted history cursor;
            // the resulting HistoryEvent is folded back by the host loop.
            Message::Back => Cmd::back(),
            Message::Forward => Cmd::forward(),
        }
    }

    pub fn subscriptions(_layout: &Shell) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view<M>(_layout: &Shell, ledger: state::View<'_>, outlet: View<M>) -> View<M>
    where
        M: From<Message> + Clone + 'static,
    {
        let header: View<M> = text("Ledger").size(28).into();

        let nav_overview: View<M> = button(text("Overview"))
            .on_press(M::from(Message::Overview))
            .into();
        let nav_entries: View<M> = button(text("Entries"))
            .on_press(M::from(Message::Entries))
            .into();
        let nav_about: View<M> = button(text("About"))
            .on_press(M::from(Message::About))
            .into();
        let back: View<M> = button(text("← Back"))
            .on_press(M::from(Message::Back))
            .into();
        let forward: View<M> = button(text("Forward →"))
            .on_press(M::from(Message::Forward))
            .into();
        let navigation: View<M> = row([nav_overview, nav_entries, nav_about, back, forward])
            .spacing(8)
            .into();

        let status: View<M> = text(format!(
            "{} entries · total {} · outstanding {}",
            ledger.entries().len(),
            state::format_cents(ledger.total_cents()),
            state::format_cents(ledger.outstanding_cents())
        ))
        .into();

        let mut children = vec![header, navigation, status];
        if let Some(notice) = ledger.notice() {
            children.push(text(notice.to_owned()).into());
        }
        children.push(container(outlet).padding(16).into());

        let content: View<M> = column(children).spacing(12).padding(16).into();
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
