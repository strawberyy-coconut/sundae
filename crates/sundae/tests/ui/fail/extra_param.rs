fn main() {}

sundae::routes! {
    "/users" (id: u32) {
        "/" => home::Page,
    }
}
