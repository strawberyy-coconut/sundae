fn main() {}

sundae::routes! {
    domain session = session;
    "/" => home::Page,
}
