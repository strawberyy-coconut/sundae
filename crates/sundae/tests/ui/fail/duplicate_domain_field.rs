fn main() {}

sundae::routes! {
    shared = Shared;
    domain session = session;
    domain session = other_session;
    "/" => home::Page,
}
