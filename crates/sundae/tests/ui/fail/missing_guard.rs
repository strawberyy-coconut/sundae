fn main() {}

mod home {
    pub struct Page;
    pub enum Message {}
}

sundae::routes! {
    "/" [guard = missing::require_admin] => home::Page,
}
