fn main() {}

sundae::routes! {
    "/" => home::Page,
    layout admin::Layout {
    }
}
