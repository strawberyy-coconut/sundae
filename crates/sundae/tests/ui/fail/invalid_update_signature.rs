fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

pub mod home {
    pub struct Page;
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }
    pub fn init() -> (Page, sundae::Cmd<Message>) {
        (Page, sundae::Cmd::none())
    }
    pub fn update(_state: &mut Page, _message: Message) {}
    pub fn view<'a>(_state: &'a Page) -> sundae::Element<'a, Message> {
        sundae::text(&sundae::Theme::light(), "home").into()
    }
    pub fn subscriptions(_state: &Page) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }
}

sundae::routes! {
    shared = Shared;
    "/" => home::Page,
}
