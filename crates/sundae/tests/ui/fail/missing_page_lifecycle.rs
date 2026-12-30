fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

pub mod home {
    pub struct Page;
}

sundae::routes! {
    shared = Shared;
    "/" => home::Page,
}
