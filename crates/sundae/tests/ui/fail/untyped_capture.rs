fn main() {}

sundae::routes! {
    "/users/{id}" {
        "/" => home::Page,
    }
}
