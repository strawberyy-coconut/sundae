//! The root layout: a persistent frame around every page.

use sundae::widget::{button, column, container, row, text};
use sundae::{Cmd, LayoutOwner, Length, Subscription, View};

use crate::routes::Route;
use crate::routes::domains::tasks;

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
    Home,
    List,
}

pub fn init() -> (Shell, Cmd<Message>) {
    (
        Shell {
            title: "Reading List".to_owned(),
        },
        Cmd::none(),
    )
}

pub fn update(_state: &mut Shell, message: Message) -> Cmd<Message> {
    match message {
        Message::Home => Cmd::push(Route::HomePage),
        Message::List => Cmd::push(Route::ListPage),
    }
}

pub fn subscriptions(_layout: &Shell) -> Subscription<Message> {
    Subscription::none()
}

pub fn view<M>(layout: &Shell, tasks: tasks::View<'_>, outlet: View<M>) -> View<M>
where
    M: From<Message> + Clone + 'static,
{
    let header: View<M> = text(layout.title.clone()).size(28).into();
    let nav_home: View<M> = button(text("Home")).on_press(M::from(Message::Home)).into();
    let nav_list: View<M> = button(text("Tasks"))
        .on_press(M::from(Message::List))
        .into();
    let navigation: View<M> = row([nav_home, nav_list]).spacing(8).into();
    let status: View<M> = text(format!("{} tasks · {} done", tasks.total(), tasks.done())).into();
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
