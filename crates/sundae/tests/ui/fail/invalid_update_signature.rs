fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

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
    pub fn update(_state: &mut Page, _message: Message) {}
    pub fn view<'a>(_state: &'a Page) -> sundae::Element<'a, Message> {
        sundae::widget::text("home").into()
    }
    pub fn subscriptions(_state: &Page) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
    }
}

sundae::routes! {
    "/" => home::Page,
}
