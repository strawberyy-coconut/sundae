fn main() {}

sundae::routes! {
    "/users/{id}" (id: u32) {
        "/posts/{id}" (id: u32) => posts::Page,
    }
}
