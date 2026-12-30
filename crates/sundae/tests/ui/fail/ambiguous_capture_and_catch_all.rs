fn main() {}

sundae::routes! {
    scope "/files" {
        "/{name}" params { name: String } => files::Named,
        "/{*rest}" => files::CatchAll,
    }
}
