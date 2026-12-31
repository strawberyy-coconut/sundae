fn main() {}

sundae::routes! {
    "/files" {
        "/{name}" (name: String) => files::Named,
        "/{*rest}" => files::CatchAll,
    }
}
