fn main() {}

sundae::routes! {
    shared = Shared;
    domain session = session;
    "/" => home::Page,
}
