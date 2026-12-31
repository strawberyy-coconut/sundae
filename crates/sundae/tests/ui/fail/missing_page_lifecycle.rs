fn main() {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared;

pub mod home {
    pub struct Page;

    #[sundae::page]
    impl Page {}
}

sundae::routes! {
    "/" => home::Page,
}
