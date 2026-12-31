fn main() {}

sundae::routes! {
    "/files/{*rest}" {
        "/" => files::Page,
    }
}
