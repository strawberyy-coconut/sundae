//! The root layout.

use sundae::widget::{button, column, container, row, text};
use sundae::{Cmd, LayoutOwner, Length, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::notebook;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub title: String,
}

pub struct ShellView<'a> {
    title: &'a str,
}

impl ShellView<'_> {
    pub fn title(&self) -> &str {
        self.title
    }
}

impl LayoutOwner for Shell {
    type Message = Message;
    type View<'a> = ShellView<'a>;

    fn view<'a>(state: &'a Self) -> Self::View<'a> {
        ShellView {
            title: &state.title,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Overview,
    Library,
    About,
}

/// Mount the shell and, if the notebook has not been read yet, ask the
/// domain to load it from storage.
pub fn init(notebook: notebook::View<'_>) -> (Shell, Cmd<Message>) {
    let hydrate = if notebook.loaded() {
        Cmd::none()
    } else {
        Cmd::send(notebook::Message::Hydrate)
    };
    (
        Shell {
            title: "Field Notes".to_owned(),
        },
        hydrate,
    )
}

pub fn update(_state: &mut Shell, message: Message) -> Cmd<Message> {
    match message {
        Message::Overview => Cmd::push(Route::OverviewPage),
        Message::Library => Cmd::push(Route::LibraryPage),
        Message::About => Cmd::push(Route::AboutPage),
    }
}

pub fn subscriptions(_layout: &Shell) -> Subscription<Message> {
    Subscription::none()
}

pub fn view<M>(
    layout: &Shell,
    notebook: notebook::View<'_>,
    outlet: View<M>,
) -> View<M>
where
    M: From<Message> + Clone + 'static,
{
    let header: View<M> = text(layout.title.clone()).size(28).into();

    let nav_overview: View<M> = button(text("Overview"))
        .on_press(M::from(Message::Overview))
        .into();
    let nav_library: View<M> = button(text("Notes"))
        .on_press(M::from(Message::Library))
        .into();
    let nav_about: View<M> = button(text("About"))
        .on_press(M::from(Message::About))
        .into();
    let navigation: View<M> = row([nav_overview, nav_library, nav_about]).spacing(8).into();

    let status: View<M> = text(format!(
        "{} notes · {} pinned",
        notebook.total(),
        notebook.pinned()
    ))
    .into();

    let body: View<M> = container(outlet).padding(16).into();

    let content: View<M> = column([header, navigation, status, body])
        .spacing(12)
        .padding(16)
        .into();
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
