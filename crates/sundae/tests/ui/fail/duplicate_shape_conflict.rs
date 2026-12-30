fn main() {}

sundae::routes! {
    scope "/users" {
        "/{id}" params { id: UserId } => users::ById,
        "/{name}" params { name: UserName } => users::ByName,
    }
}
