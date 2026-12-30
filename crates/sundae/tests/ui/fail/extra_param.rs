fn main() {}

sundae::routes! {
    scope "/users" params { id: u32 } {
        "/" => home::Page,
    }
}
