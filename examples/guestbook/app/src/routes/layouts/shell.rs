//! The persistent root layout for Guestbook.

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
    Wall,
    Compose,
    About,
    Login,
    SignOut,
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
            Message::Wall => Cmd::push(Route::WallPage),
            Message::Compose => Cmd::push(Route::ComposePage),
            Message::About => Cmd::push(Route::AboutPage),
            Message::Login => Cmd::push(Route::LoginPage),
            Message::SignOut => Cmd::send(state::Message::SignOut),
            Message::Back => Cmd::back(),
            Message::Forward => Cmd::forward(),
        }
    }

    pub fn subscriptions(_layout: &Shell) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view<M>(_layout: &Shell, session: state::View<'_>, outlet: View<M>) -> View<M>
    where
        M: From<Message> + Clone + 'static,
    {
        let header: View<M> = text("Guestbook").size(28).into();

        let nav_wall: View<M> = button(text("Wall")).on_press(M::from(Message::Wall)).into();
        let nav_compose: View<M> = button(text("Compose"))
            .on_press(M::from(Message::Compose))
            .into();
        let nav_about: View<M> = button(text("About"))
            .on_press(M::from(Message::About))
            .into();
        let auth: View<M> = if session.signed_in() {
            button(text("Sign out"))
                .on_press(M::from(Message::SignOut))
                .into()
        } else {
            button(text("Sign in"))
                .on_press(M::from(Message::Login))
                .into()
        };
        let back: View<M> = button(text("← Back"))
            .on_press(M::from(Message::Back))
            .into();
        let forward: View<M> = button(text("Forward →"))
            .on_press(M::from(Message::Forward))
            .into();
        let navigation: View<M> = row([nav_wall, nav_compose, nav_about, auth, back, forward])
            .spacing(8)
            .into();

        let status: View<M> = text(format!(
            "{} · seed: {}",
            session
                .user()
                .map(|user| format!("signed in as {user}"))
                .unwrap_or_else(|| "signed out".to_owned()),
            session.load_label()
        ))
        .into();

        let mut children = vec![header, navigation, status];
        if let Some(notice) = session.notice() {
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
