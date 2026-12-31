fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

pub mod shell {

    use super::Cmd;
    pub struct Shell;
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }
    #[sundae::layout]
    impl Shell {
    pub fn init() -> (Shell, Cmd<Message>) {
        (Shell, Cmd::none())
    }
    pub fn update(_state: &mut Shell, _message: Message) -> Cmd<Message> {
        Cmd::none()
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
}

pub mod home {

    use super::Cmd;
    pub struct Page;
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }
    #[sundae::page]
    impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page, Cmd::none())
    }
    pub fn update(_state: &mut Page, _message: Message) -> Cmd<Message> {
        Cmd::none()
    }
    pub fn view<'a>(_state: &'a Page) -> sundae::Element<'a, Message> {
        sundae::widget::text("home").into()
    }
    pub fn subscriptions(_state: &Page) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
    }
}

sundae::routes! {
    layout shell::Shell {
        "/" => home::Page,
    }
}
