fn main() {}

sundae::routes! {
    "/files/{*rest}" (rest: String) => files::Page,
}
