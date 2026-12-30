fn main() {}

sundae::routes! {
    "/files/{*rest}" params { rest: String } => files::Page,
}
