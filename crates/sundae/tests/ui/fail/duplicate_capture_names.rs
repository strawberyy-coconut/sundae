fn main() {}

sundae::routes! {
    scope "/users/{id}" params { id: u32 } {
        "/posts/{id}" params { id: u32 } => posts::Page,
    }
}
