//! The root layout.

use sundae::{
    Cmd, LayoutOwner, Length, Subscription, Theme, View, button, column, container, heading,
    row, text,
};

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
    let theme = Theme::light();
    let header: View<M> = heading(&theme, layout.title.clone()).into();

    let nav_overview: View<M> = button(&theme, text(&theme, "Overview"))
        .on_press(M::from(Message::Overview))
        .into();
    let nav_library: View<M> = button(&theme, text(&theme, "Notes"))
        .on_press(M::from(Message::Library))
        .into();
    let nav_about: View<M> = button(&theme, text(&theme, "About"))
        .on_press(M::from(Message::About))
        .into();
    let navigation: View<M> = row([nav_overview, nav_library, nav_about])
        .spacing(theme.spacing.sm)
        .into();

    let status: View<M> = text(
        &theme,
        format!("{} notes · {} pinned", notebook.total(), notebook.pinned()),
    )
    .into();

    let body: View<M> = container(&theme, outlet).padding(theme.spacing.lg).into();

    let content: View<M> = column([header, navigation, status, body])
        .spacing(theme.spacing.md)
        .padding(theme.spacing.lg)
        .into();
    container(&theme, content)
        .background(theme.palette.background)
        .text_color(theme.palette.text)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
