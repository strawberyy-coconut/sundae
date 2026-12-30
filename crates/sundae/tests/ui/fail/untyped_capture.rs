fn main() {}

sundae::routes! {
    scope "/users/{id}" {
        "/" => home::Page,
    }
}
