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
    pub fn update(_state: &mut Page, _message: Message) -> Cmd<Message> {
        Cmd::none()
    }
    pub fn view(_state: &Page) {}
    pub fn subscriptions(_state: &Page) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
    }
}

sundae::routes! {
    "/" => home::Page,
}
