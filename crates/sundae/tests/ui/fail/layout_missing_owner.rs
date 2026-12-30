fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

pub mod shell {
    pub struct Shell;
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }
    pub fn init() -> (Shell, sundae::Cmd<Message>) {
        (Shell, sundae::Cmd::none())
    }
    pub fn update(_state: &mut Shell, _message: Message) -> sundae::Cmd<Message> {
        sundae::Cmd::none()
    }
    pub fn view<'a, M>(_state: &'a Shell, outlet: sundae::Element<'a, M>) -> sundae::Element<'a, M>
    where
        M: From<Message> + Clone + 'a,
    {
        outlet
    }
    pub fn subscriptions(_state: &Shell) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
}

pub mod home {
    pub struct Page;
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }
    pub fn init() -> (Page, sundae::Cmd<Message>) {
        (Page, sundae::Cmd::none())
    }
    pub fn update(_state: &mut Page, _message: Message) -> sundae::Cmd<Message> {
        sundae::Cmd::none()
    }
    pub fn view<'a>(_state: &'a Page) -> sundae::Element<'a, Message> {
        sundae::text(&sundae::Theme::light(), "home").into()
    }
    pub fn subscriptions(_state: &Page) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
}

sundae::routes! {
    shared = Shared;
    layout shell::Shell {
        "/" => home::Page,
    }
}
