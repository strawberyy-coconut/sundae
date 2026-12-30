fn main() {}

sundae::routes! {
    scope "/files/{*rest}" {
        "/" => files::Page,
    }
}
